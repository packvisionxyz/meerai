import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../bridge/rust_bridge.dart';
import '../../theme/app_theme.dart';
import '../../ui/widgets/app_divider.dart';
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
import '../../ui/widgets/tap_surface.dart';
import '../../ui/widgets/workbench_header.dart';
import 'hub_agent_inspector.dart';
import 'hub_controller.dart';
import 'hub_drawer_panel.dart';
import 'hub_inline_cards.dart';
import 'hub_workspace_settings_dialog.dart';

class HubCanvasActions {
  const HubCanvasActions({
    required this.onOpenInspectorTab,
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

  final ValueChanged<HubInspectorTab> onOpenInspectorTab;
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
    final sessionCount = hub.threadsForAgent(activeAgent.id).length;
    final memScope =
        (!activeAgent.isOrchestrator &&
            (activeAgent.workerType?.trim().isNotEmpty == true))
        ? 'worker_type:${activeAgent.workerType!.trim()}'
        : 'workspace';
    final memCount = hub.memoriesForScope(memScope).length;

    Widget chip({
      required Key key,
      required IconData icon,
      required String label,
      required HubInspectorTab tab,
    }) {
      final targetKind = switch (tab) {
        HubInspectorTab.sessions => HubDrawerTab.sessions,
        HubInspectorTab.behaviors => HubDrawerTab.behaviors,
        HubInspectorTab.memory => HubDrawerTab.memory,
      };
      final selected = drawerOpen && activeDrawerKind == targetKind;
      return KeyedSubtree(
        key: key,
        child: TapSurface(
          borderRadius: AppRadii.radiusMd,
          selected: selected,
          selectedColor: colors.sidebarAccent,
          onTap: () => actions.onOpenInspectorTab(tab),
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
                    color: selected
                        ? colors.foreground
                        : colors.mutedForeground,
                  ),
                ),
              ],
            ),
          ),
        ),
      );
    }

    return WorkbenchHeader(
      height: 40,
      showBottomBorder: true,
      leading: Icon(
        activeAgent.isOrchestrator
            ? Icons.auto_awesome_outlined
            : Icons.smart_toy_outlined,
        size: 15,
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
                fontSize: 13,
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
      trailing: [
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
                  onPressed: () =>
                      actions.onOpenWorkspaceSettings(HubWorkspaceSection.team),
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
            run: hub.latestRunForAgent(workers[i].id),
            controller: hub,
            bridge: bridge,
            flat: true,
          ),
        ],
      ],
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
    final workers = hub.chatWorkers;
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
        workers.isEmpty &&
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
              description:
                  'Create a workspace to chat with an Assistant that organizes tasks, helpers, and routines for you.',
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
        if (workers.isNotEmpty)
          Padding(
            key: const ValueKey('workers-strip'),
            padding: const EdgeInsets.only(bottom: AppSpacing.sm),
            child: _buildActiveWorkersStrip(context, workers),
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
      composer: _buildComposer(context),
    );
  }
}
