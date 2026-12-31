import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../bridge/rust_bridge.dart';
import '../../theme/app_theme.dart';
import '../../ui/widgets/app_divider.dart';
import '../../ui/widgets/app_icons.dart';
import '../../ui/widgets/approval_mode_menu.dart';
import '../../ui/widgets/brand_mark.dart';
import '../../ui/widgets/chat_commands.dart';
import '../../ui/widgets/chat_composer_binding.dart';
import '../../ui/widgets/chat_section.dart';
import '../../ui/widgets/composer.dart';
import '../../ui/widgets/composer_model_indicator.dart';
import '../../ui/widgets/empty_state.dart';
import '../../ui/widgets/markdown_view.dart';
import '../../ui/widgets/starter_prompts.dart';
import '../../ui/widgets/copy_button.dart' show PulsingDot;
import '../../ui/widgets/tap_surface.dart';
import '../../ui/widgets/workbench_header.dart';
import 'hub_controller.dart';
import 'hub_drawer_panel.dart';
import 'hub_inline_cards.dart';
import 'hub_workspace_settings_dialog.dart';

class HubCanvasActions {
  const HubCanvasActions({
    required this.onToggleDrawer,
    required this.onOpenWorkspaceSettings,
    required this.onOpenCreateWorkspace,
    required this.onOpenAddFolder,
    required this.onTranscriptFileTap,
    required this.onApplyStarter,
    required this.onSend,
    required this.onAttachImages,
    required this.onAttachFile,
    required this.onAttachFolder,
    required this.onRemoveAttachment,
    required this.onOpenDiagnose,
    required this.onOpenModelPicker,
    this.onSteerQueued,
    this.onEditQueued,
    this.onRemoveQueued,
  });

  final VoidCallback onToggleDrawer;
  final ValueChanged<HubWorkspaceSection> onOpenWorkspaceSettings;
  final VoidCallback onOpenCreateWorkspace;
  final VoidCallback onOpenAddFolder;
  final FileLinkCallback onTranscriptFileTap;
  final ValueChanged<StarterPrompt> onApplyStarter;
  final VoidCallback onSend;
  final VoidCallback onAttachImages;
  final VoidCallback onAttachFile;
  final VoidCallback onAttachFolder;
  final ValueChanged<String> onRemoveAttachment;
  final VoidCallback onOpenDiagnose;
  final VoidCallback onOpenModelPicker;
  final ValueChanged<HubRun>? onSteerQueued;
  final ValueChanged<HubRun>? onEditQueued;
  final ValueChanged<HubRun>? onRemoveQueued;
}

class HubChatCanvas extends StatelessWidget {
  const HubChatCanvas({
    super.key,
    required this.hub,
    required this.ready,
    required this.sending,
    this.bridge,
    required this.composer,
    required this.starterPrompts,
    required this.drawerOpen,
    required this.activeDrawerKind,
    required this.actions,
  });

  final HubController hub;
  final bool ready;
  final bool sending;
  final MeeraiRustBridge? bridge;
  final ChatComposerBinding composer;
  final List<StarterPrompt> starterPrompts;
  final bool drawerOpen;
  final HubDrawerTab? activeDrawerKind;
  final HubCanvasActions actions;

  Widget _buildContextHeader(
    BuildContext context,
    HubAgent activeAgent,
    HubAgent? orch,
    bool chattingWithWorker,
  ) {
    final colors = AppColors.of(context);
    final roleLabel = activeAgent.isOrchestrator
        ? 'Assistant'
        : friendlyWorkerRole(activeAgent.workerType);

    return WorkbenchHeader(
      height: 40,
      showBottomBorder: true,
      leading: Icon(
        activeAgent.isOrchestrator
            ? Icons.auto_awesome_outlined
            : Icons.smart_toy_outlined,
        size: 16,
        color: colors.mutedForeground,
      ),
      center: Row(
        children: [
          Flexible(
            child: Text(
              chattingWithWorker
                  ? '${activeAgent.name} · $roleLabel'
                  : 'Assistant',
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: TextStyle(
                fontSize: 14.0,
                fontWeight: FontWeight.w600,
                color: colors.foregroundStrong,
              ),
            ),
          ),
          if (chattingWithWorker && orch != null) ...[
            const SizedBox(width: 6),
            Flexible(
              child: TextButton(
                style: AppButtonStyles.compactText(context),
                onPressed: () => unawaited(hub.selectChatAgent(orch.id)),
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
      trailing: const [],
    );
  }

  Widget _buildHelpersDock(List<HubAgent> workers) {
    return _HubHelpersBar(
      workers: workers,
      hub: hub,
      bridge: bridge,
      onManageTeam: () =>
          actions.onOpenWorkspaceSettings(HubWorkspaceSection.team),
    );
  }

  Widget _buildChatArea(BuildContext context) {
    final rawEvents = hub.activeEvents;
    final events =
        (rawEvents != null &&
            (hub.activeSessionId == null ||
                rawEvents.sessionId == hub.activeSessionId))
        ? rawEvents
        : null;
    final entries = events?.entries ?? const <HubTranscriptEntry>[];
    final inbox = hub.inboxItems;
    final permissions = hub.permissionRequests;
    final envs = hub.envRequests;
    final streamingText = events?.streamingText ?? '';
    final streamingReasoning = events?.streamingReasoning ?? '';
    final isStreaming =
        streamingText.isNotEmpty ||
        streamingReasoning.isNotEmpty ||
        hub.isSecretaryRunning;
    final isEmpty =
        entries.isEmpty &&
        !isStreaming &&
        inbox.isEmpty &&
        permissions.isEmpty &&
        envs.isEmpty;

    final ws = hub.currentWorkspace;
    final Widget emptyState;
    if (ws == null) {
      emptyState = !ready
          ? const EmptyState(
              customIcon: BrandMark(size: 46, subtle: true),
              title: 'How can I help today?',
              maxWidth: 740,
            )
          : EmptyState(
              icon: Icons.hub_outlined,
              title: 'Welcome to Meerai Hub',
              description: 'Create a workspace to chat with an Assistant that organizes tasks, helpers, and routines for you.',
              actions: [
                FilledButton.icon(
                  key: const Key('hub-empty-create-workspace'),
                  onPressed: actions.onOpenCreateWorkspace,
                  icon: const Icon(Icons.add, size: 16),
                  label: const Text('Create workspace'),
                ),
                OutlinedButton.icon(
                  onPressed: actions.onOpenAddFolder,
                  icon: const Icon(Icons.folder_open_outlined, size: 15),
                  label: const Text('Add existing folder'),
                ),
              ],
            );
    } else {
      emptyState = EmptyState(
        customIcon: const BrandMark(size: 46, subtle: true),
        title: 'How can I help with ${ws.name}?',
        maxWidth: 740,
        footer: StarterPromptList(
          prompts: starterPrompts,
          onSelected: actions.onApplyStarter,
        ),
      );
    }

    return ChatTranscriptView(
      restoreKey:
          'hub:${hub.selectedWorkspace ?? "none"}:${hub.activeSessionId ?? "chat"}',
      scrollController: composer.scrollController,
      foldCache: composer.foldCache,
      source: ChatTimelineSource.fromHub(
        scopeKey: '${hub.selectedWorkspace}:${hub.activeSessionId}',
        entries: entries,
      ),
      loading: hub.loadingEvents,
      isEmpty: isEmpty,
      emptyState: emptyState,
      streaming: ChatStreamingState(
        active: isStreaming,
        text: streamingText,
        reasoning: streamingReasoning,
        activeTool: events?.activeTool,
      ),
      workspaceRoot: ws?.workspace,
      bridge: bridge,
      onOpenFile: actions.onTranscriptFileTap,
      assistantCopyKeyBuilder: (entry) => Key('hub-copy-assistant-${entry.id}'),
      leadingItems: [
        if (events?.hasMore == true)
          Padding(
            key: const ValueKey('load-earlier'),
            padding: const EdgeInsets.only(bottom: AppSpacing.md),
            child: Center(
              child: OutlinedButton.icon(
                style: AppButtonStyles.compactOutlined(context),
                onPressed: () => unawaited(hub.loadOlderSessionEvents()),
                icon: const Icon(Icons.expand_less, size: 15),
                label: const Text('Load earlier messages'),
              ),
            ),
          ),
      ],
      trailingItems: [
        for (final item in inbox)
          Padding(
            key: ValueKey('inbox-${item.requestId}'),
            padding: const EdgeInsets.only(bottom: AppSpacing.sm),
            child: InlineApprovalCard(item: item, controller: hub),
          ),
        for (final req in permissions)
          Padding(
            key: ValueKey('perm-${req.id}'),
            padding: const EdgeInsets.only(bottom: AppSpacing.sm),
            child: InlinePermissionCard(request: req, controller: hub),
          ),
        for (final req in envs)
          Padding(
            key: ValueKey('env-${req.id}'),
            padding: const EdgeInsets.only(bottom: AppSpacing.sm),
            child: InlineEnvCard(request: req, controller: hub),
          ),
      ],
    );
  }

  Widget _buildComposer(BuildContext context) {
    final hasWorkspace = hub.currentWorkspace != null;
    final activeAgent = hub.activeChatAgent;
    final isOrchestrator = activeAgent == null || activeAgent.isOrchestrator;
    final events = hub.activeEvents;
    final ws = hub.currentWorkspace;
    final modelLabel = events?.model ?? ws?.defaultModel ?? 'Select model';
    final modelProviderId =
        activeAgent?.provider ?? events?.provider ?? ws?.defaultProvider;
    final modelId = activeAgent?.model ?? events?.model ?? ws?.defaultModel;
    final modeLabel =
        events?.approvalMode ?? activeAgent?.approvalMode ?? 'ask';
    final recipientLabel = isOrchestrator ? 'Assistant' : activeAgent.name;
    final canSend = ready && hasWorkspace && !hub.isActiveChatAgentTerminated;
    final queuedRuns = hub.activeQueuedRuns;

    return ValueListenableBuilder<ChatAutocompleteState>(
      valueListenable: composer.autocomplete,
      builder: (context, _, _) => Composer(
        controller: composer.textController,
        focusNode: composer.focusNode,
        inputKey: const Key('hub-composer-input'),
        sendButtonKey: const Key('hub-send-button'),
        stopButtonKey: const Key('hub-stop-button'),
        enabled: !ready || (hasWorkspace && !hub.isActiveChatAgentTerminated),
        sendEnabled: canSend,
        isRunning: hub.isSecretaryRunning,
        allowQueueWhileRunning: true,
        isSending: sending || hub.sending,
        hintText: !ready
            ? 'Message your Assistant…'
            : hasWorkspace
            ? (isOrchestrator
                  ? 'Message your Assistant… (/ commands, @ skills & files)'
                  : 'Message ${activeAgent.name}… (/ commands, @ skills & files)')
            : 'Create or pick a workspace to start…',
        onSend: actions.onSend,
        onStop: () => unawaited(hub.cancelActiveRun()),
        queue: ComposerQueueConfig(
          prompts: queuedRuns.map((r) => r.prompt).toList(growable: false),
          onSteer: actions.onSteerQueued == null
              ? null
              : (i) {
                  if (i >= 0 && i < queuedRuns.length) {
                    actions.onSteerQueued!(queuedRuns[i]);
                  }
                },
          onEdit: actions.onEditQueued == null
              ? null
              : (i) {
                  if (i >= 0 && i < queuedRuns.length) {
                    actions.onEditQueued!(queuedRuns[i]);
                  }
                },
          onRemove: actions.onRemoveQueued == null
              ? null
              : (i) {
                  if (i >= 0 && i < queuedRuns.length) {
                    actions.onRemoveQueued!(queuedRuns[i]);
                  }
                },
        ),
        attachments: ComposerAttachmentsConfig(
          items: List.unmodifiable(composer.attachments),
          onAttachImage: (ready && hasWorkspace)
              ? actions.onAttachImages
              : null,
          onAttachFile: (ready && hasWorkspace) ? actions.onAttachFile : null,
          onAttachFolder: (ready && hasWorkspace)
              ? actions.onAttachFolder
              : null,
          onRemove: actions.onRemoveAttachment,
        ),
        autocomplete: composer.autocomplete.configFor(composer.textController),
        diagnostics: ComposerDiagnosticsConfig(
          contextBreakdown: hub.activeEvents?.context,
          metrics: hub.activeEvents?.metrics,
          onOpenDiagnose: ready ? actions.onOpenDiagnose : null,
        ),
        maxWidth: 760,
        headerBar: ws == null
            ? null
            : SingleChildScrollView(
                scrollDirection: Axis.horizontal,
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    ComposerHeaderAction(
                      icon: Icons.folder_outlined,
                      label: ws.name,
                      tooltip: ws.workspace,
                    ),
                    if (!isOrchestrator) ...[
                      const SizedBox(width: 8),
                      ComposerHeaderAction(
                        icon: Icons.smart_toy_outlined,
                        label: recipientLabel,
                        tooltip: 'Active recipient',
                      ),
                    ],
                  ],
                ),
              ),
        leadingControls: [
          ComposerModelChip(
            key: const Key('hub-composer-model-button'),
            catalog: hub.providersCatalog,
            providerId: modelProviderId,
            modelId: modelId,
            label: modelLabel,
            onTap: ready && hasWorkspace ? actions.onOpenModelPicker : null,
          ),
        ],
        trailingControls: [
          if (!isOrchestrator)
            ApprovalModeMenu(
              menuKey: const Key('hub-approval-mode-menu'),
              currentMode: modeLabel,
              enabled: ready,
              onSelected: (next) => unawaited(hub.setSessionMode(next)),
            ),
        ],
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final activeAgent = hub.activeChatAgent;
    final orch = hub.orchestrator;
    final hasWorkspace = hub.currentWorkspace != null;
    final chattingWithWorker =
        activeAgent != null && !activeAgent.isOrchestrator;

    return ChatSection(
      topBanners: [
        if (hub.error != null)
          NoticeBanner(
            message: hub.error!,
            tone: AppTone.destructive,
            onDismiss: hub.dismissError,
          ),
        if (hub.notice != null)
          NoticeBanner(
            message: hub.notice!,
            tone: AppTone.success,
            scrollable: true,
            onDismiss: hub.dismissNotice,
          ),
        if (hasWorkspace && ready && orch == null && !chattingWithWorker)
          NoticeBanner(
            message: 'No Assistant is active for this workspace.',
            tone: AppTone.warning,
            icon: Icons.info_outline,
            actions: [
              FilledButton(
                key: const Key('hub-ensure-orchestrator-button'),
                style: AppButtonStyles.compactFilled(context),
                onPressed: () => unawaited(hub.ensureOrchestrator()),
                child: const Text('Create Assistant'),
              ),
            ],
          ),
        if (activeAgent != null && activeAgent.isPaused)
          NoticeBanner(
            message: '"${activeAgent.name}" is paused.',
            tone: AppTone.warning,
            icon: Icons.pause_circle_outline,
            actions: [
              FilledButton(
                key: const Key('hub-resume-agent-button'),
                style: AppButtonStyles.compactFilled(context),
                onPressed: () => unawaited(hub.resumeAgent(activeAgent.id)),
                child: const Text('Resume'),
              ),
            ],
          ),
        if (activeAgent != null && activeAgent.isTerminated)
          NoticeBanner(
            message:
                'Read-only history for stopped helper "${activeAgent.name}".',
            tone: AppTone.neutral,
            icon: Icons.history,
            actions: [
              if ((activeAgent.workerType ?? '').isNotEmpty)
                OutlinedButton(
                  style: AppButtonStyles.compactOutlined(context),
                  onPressed: () => unawaited(
                    hub.spawnAndSelectWorker(activeAgent.workerType!),
                  ),
                  child: Text(
                    'Start new ${friendlyWorkerRole(activeAgent.workerType)}',
                  ),
                ),
              if (orch != null)
                TextButton(
                  style: AppButtonStyles.compactText(context),
                  onPressed: () => unawaited(hub.selectChatAgent(orch.id)),
                  child: const Text('Back to Assistant'),
                ),
            ],
          ),
      ],
      header: (activeAgent != null && hasWorkspace)
          ? _buildContextHeader(context, activeAgent, orch, chattingWithWorker)
          : null,
      transcript: _buildChatArea(context),
      aboveComposer:
          (hasWorkspace && !chattingWithWorker && hub.chatWorkers.isNotEmpty)
          ? _buildHelpersDock(hub.chatWorkers)
          : null,
      composer: _buildComposer(context),
    );
  }
}

class _HubHelpersBar extends StatefulWidget {
  const _HubHelpersBar({
    required this.workers,
    required this.hub,
    required this.onManageTeam,
    this.bridge,
  });

  final List<HubAgent> workers;
  final HubController hub;
  final VoidCallback onManageTeam;
  final MeeraiRustBridge? bridge;

  @override
  State<_HubHelpersBar> createState() => _HubHelpersBarState();
}

class _HubHelpersBarState extends State<_HubHelpersBar> {
  bool _expanded = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final workers = widget.workers;
    var needsAttention = 0;
    var working = 0;
    for (final w in workers) {
      final state = (widget.hub.latestRunForAgent(w.id)?.state ?? w.state)
          .toLowerCase();
      if (state == 'parked' || state == 'failed' || state == 'interrupted') {
        needsAttention++;
      } else if (state == 'running' || state == 'queued' || state == 'active') {
        working++;
      }
    }

    final summary = needsAttention > 0
        ? (needsAttention == 1
              ? '1 helper needs attention'
              : '$needsAttention helpers need attention')
        : working > 0
        ? (working == 1 ? '1 helper working' : '$working helpers working')
        : (workers.length == 1
              ? '1 helper paused'
              : '${workers.length} helpers paused');
    final dotColor = needsAttention > 0
        ? colors.warning
        : working > 0
        ? colors.info
        : colors.mutedForeground;

    return Center(
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 760),
        child: Padding(
          key: const Key('hub-active-workers-strip'),
          padding: const EdgeInsets.fromLTRB(
            AppSpacing.lg,
            0,
            AppSpacing.lg,
            AppSpacing.sm,
          ),
          child: Container(
            decoration: BoxDecoration(
              color: colors.card,
              borderRadius: AppRadii.radiusLg,
              border: Border.all(
                color: needsAttention > 0
                    ? colors.tintBorder(colors.warning)
                    : colors.border,
              ),
            ),
            clipBehavior: Clip.antiAlias,
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              mainAxisSize: MainAxisSize.min,
              children: [
                SelectionContainer.disabled(
                  child: TapSurface(
                    key: const Key('hub-helpers-bar-toggle'),
                    borderRadius: BorderRadius.zero,
                    onTap: () => setState(() => _expanded = !_expanded),
                    child: Padding(
                      padding: const EdgeInsets.symmetric(
                        horizontal: AppSpacing.md,
                        vertical: 7,
                      ),
                      child: Row(
                        children: [
                          PulsingDot(
                            color: dotColor,
                            size: 7,
                            pulse: working > 0,
                          ),
                          const SizedBox(width: AppSpacing.sm),
                          Expanded(
                            child: Text(
                              summary,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: TextStyle(
                                fontSize: 13.0,
                                fontWeight: FontWeight.w500,
                                color: needsAttention > 0
                                    ? colors.warningText
                                    : colors.foreground,
                              ),
                            ),
                          ),
                          TextButton(
                            style: AppButtonStyles.xsText(context),
                            onPressed: widget.onManageTeam,
                            child: const Text('Manage team'),
                          ),
                          const SizedBox(width: 4),
                          ChevronIcon.disclosure(
                            expanded: _expanded,
                            size: 14,
                            color: colors.mutedForeground,
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
                if (_expanded)
                  ConstrainedBox(
                    constraints: const BoxConstraints(maxHeight: 260),
                    child: SingleChildScrollView(
                      padding: const EdgeInsets.symmetric(
                        horizontal: AppSpacing.sm,
                      ),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: [
                          const AppDivider(),
                          for (var i = 0; i < workers.length; i++) ...[
                            if (i > 0) const AppDivider(),
                            InlineWorkerCard(
                              worker: workers[i],
                              run: widget.hub.latestRunForAgent(workers[i].id),
                              controller: widget.hub,
                              bridge: widget.bridge,
                              flat: true,
                            ),
                          ],
                        ],
                      ),
                    ),
                  ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
