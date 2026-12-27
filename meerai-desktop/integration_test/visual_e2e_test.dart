import 'dart:async';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/api/agent_api_client.dart';
import 'package:meerai_desktop/api/hub_api_client.dart';
import 'package:meerai_desktop/api/protocol_models.dart';
import 'package:meerai_desktop/api/sse_client.dart';
import 'package:meerai_desktop/bridge/rust_bridge.dart';
import 'package:meerai_desktop/config/desktop_config.dart';
import 'package:meerai_desktop/config/meerai_paths.dart';
import 'package:meerai_desktop/daemon/daemon_client.dart';
import 'package:meerai_desktop/daemon/daemon_controller.dart';
import 'package:meerai_desktop/daemon/secret_store.dart';
import 'package:meerai_desktop/daemon/daemon_lock.dart';
import 'package:meerai_desktop/plugins/plugin_manager.dart';
import 'package:meerai_desktop/ui/settings_window.dart';
import 'package:window_manager/window_manager.dart';

class _MemSecretStore implements OperatorSecretStore {
  String? _secret;

  @override
  Future<void> clearSecret() async => _secret = null;

  @override
  Future<String> generateAndStore() async => _secret = 'local-secret';

  @override
  Future<String?> readSecret() async => _secret;

  @override
  Future<SecretStoreStatus> status() async =>
      SecretStoreStatus(keychainAvailable: true, configured: _secret != null);

  @override
  Future<void> storeSecret(String secret) async => _secret = secret;
}

class _MemLockReader implements DaemonLockReader {
  @override
  Future<DaemonLockInfo?> read(String path) async =>
      const DaemonLockInfo(pid: 4242, port: 28860, startedAtMs: 1000);
}

class _NoopProcessHandle implements DaemonProcessHandle {
  final _stdout = StreamController<String>.broadcast();
  final _stderr = StreamController<String>.broadcast();
  final _exit = Completer<int>();

  @override
  int get pid => 4242;

  @override
  Stream<String> get stdoutLines => _stdout.stream;

  @override
  Stream<String> get stderrLines => _stderr.stream;

  @override
  Future<int> get exitCode => _exit.future;

  @override
  bool kill([ProcessSignal signal = ProcessSignal.sigterm]) {
    if (!_exit.isCompleted) _exit.complete(0);
    return true;
  }
}

class _NoopProcessStarter implements DaemonProcessStarter {
  @override
  Future<ProcessResult> run(String executable, List<String> arguments) async =>
      ProcessResult(100, 0, '', '');

  @override
  Future<DaemonProcessHandle> start(
    String executable,
    List<String> arguments, {
    Map<String, String>? environment,
    String? workingDirectory,
  }) async => _NoopProcessHandle();
}

class _FakeDaemonApi implements DaemonApiClient {
  final _events = StreamController<String>.broadcast();

  @override
  void close() => unawaited(_events.close());

  @override
  Future<HealthInfo?> fetchHealth(int port) async => const HealthInfo(
    status: 'ok',
    port: 28860,
    exposure: 'local_only',
    hubEnabled: true,
  );

  @override
  Future<int?> fetchHubPendingCount(
    int port, {
    OperatorCredentials? credentials,
  }) async => 0;

  @override
  Future<DaemonStatusFetchResult> fetchStatus(
    int port, {
    OperatorCredentials? credentials,
  }) async => const DaemonStatusFetchResult.unreachable();

  @override
  Stream<String> subscribeHubEvents(
    int port, {
    OperatorCredentials? credentials,
  }) => _events.stream;

  @override
  Future<JwksTestResult> testCloudflareJwks(String teamDomain) async =>
      const JwksTestResult(ok: true, message: 'ok', keyCount: 2, elapsedMs: 12);
}

ProvidersCatalog _sampleProvidersCatalog() {
  return const ProvidersCatalog(
    defaultProvider: 'openkodo',
    providers: [
      ProviderSummary(
        id: 'openkodo',
        displayName: 'OpenKodo',
        adapter: 'openai',
        configured: true,
        defaultModel: 'deepseek-v4.1-flash-1214',
      ),
      ProviderSummary(
        id: 'gemini',
        displayName: 'Gemini',
        adapter: 'gemini',
        configured: true,
        defaultModel: 'gemini-2.5-flash',
      ),
      ProviderSummary(
        id: 'anthropic',
        displayName: 'Anthropic',
        adapter: 'anthropic',
        configured: false,
        defaultModel: 'claude-sonnet-4-6',
      ),
    ],
    models: [
      ModelItem(
        id: 'deepseek-v4.1-flash-1214',
        provider: 'openkodo',
        displayName: 'deepseek-v4.1-flash-1214',
        contextWindowTokens: 128000,
        supportsReasoning: true,
        supportsTools: true,
      ),
      ModelItem(
        id: 'deep-research-max-preview-04-2026',
        provider: 'gemini',
        displayName: 'deep-research-max-preview-04-2026',
        contextWindowTokens: 1048576,
        supportsReasoning: true,
        supportsTools: true,
      ),
      ModelItem(
        id: 'deep-research-preview-04-2026',
        provider: 'gemini',
        displayName: 'deep-research-preview-04-2026',
        contextWindowTokens: 1048576,
        supportsReasoning: true,
        supportsTools: true,
      ),
      ModelItem(
        id: 'gemini-2.5-flash',
        provider: 'gemini',
        displayName: 'gemini-2.5-flash',
        contextWindowTokens: 1048576,
        supportsReasoning: true,
        supportsTools: true,
      ),
      ModelItem(
        id: 'gemini-2.5-flash-lite',
        provider: 'gemini',
        displayName: 'gemini-2.5-flash-lite',
        contextWindowTokens: 1048576,
        supportsReasoning: true,
        supportsTools: true,
      ),
      ModelItem(
        id: 'gemini-2.5-pro',
        provider: 'gemini',
        displayName: 'gemini-2.5-pro',
        contextWindowTokens: 1048576,
        supportsReasoning: true,
        supportsTools: true,
      ),
      ModelItem(
        id: 'gemini-3-flash-preview',
        provider: 'gemini',
        displayName: 'gemini-3-flash-preview',
        contextWindowTokens: 1048576,
        supportsReasoning: true,
        supportsTools: true,
      ),
      ModelItem(
        id: 'gemini-3.1-flash-lite',
        provider: 'gemini',
        displayName: 'gemini-3.1-flash-lite',
        contextWindowTokens: 1048576,
        supportsReasoning: true,
        supportsTools: true,
      ),
      ModelItem(
        id: 'gemini-4-hydrogen',
        provider: 'gemini',
        displayName: 'gemini-4-hydrogen',
        contextWindowTokens: 1048576,
        supportsReasoning: true,
        supportsTools: true,
      ),
      ModelItem(
        id: 'claude-sonnet-4-6',
        provider: 'anthropic',
        displayName: 'claude-sonnet-4-6',
        contextWindowTokens: 200000,
        supportsReasoning: true,
        supportsTools: true,
      ),
    ],
    recentModels: {
      'gemini': ['gemini-4-hydrogen'],
      'openkodo': ['deepseek-v4.1-flash-1214'],
    },
  );
}

class _RichHubApi extends HubApiClient {
  _RichHubApi({required super.target});

  final _sse = StreamController<SseEvent>.broadcast();
  final _ws = '/workspace/packvision';

  final List<HubWorkspace> _workspaces = const [
    HubWorkspace(
      workspace: '/workspace/packvision',
      name: 'PackVision',
      defaultProvider: 'openkodo',
      defaultModel: 'deepseek-v4.1-flash-1214',
      defaultEffort: 'high',
      orchestrator: HubAgent(
        id: 'orch-1',
        name: 'Assistant',
        workspace: '/workspace/packvision',
        role: 'orchestrator',
        state: 'active',
        lifecycle: 'orchestrator',
        provider: 'openkodo',
        model: 'deepseek-v4.1-flash-1214',
      ),
      workerCount: 2,
      runningRuns: 0,
      failedRuns: 0,
      discovery: HubWorkspaceDiscovery(
        mcpTrust: 'trusted',
        hooksTrust: 'absent',
        toolsTrust: 'absent',
        cronsTrust: 'trusted',
        connectorsTrust: 'trusted',
      ),
    ),
  ];

  final List<HubAgent> _agents = const [
    HubAgent(
      id: 'orch-1',
      name: 'Assistant',
      workspace: '/workspace/packvision',
      role: 'orchestrator',
      state: 'active',
      lifecycle: 'orchestrator',
      provider: 'openkodo',
      model: 'deepseek-v4.1-flash-1214',
    ),
    HubAgent(
      id: 'w-explorer',
      name: 'PackVision-explorer',
      workspace: '/workspace/packvision',
      role: 'worker',
      state: 'idle',
      workerType: 'explorer',
      lifecycle: 'persistent',
      provider: 'gemini',
      model: 'gemini-2.5-flash',
    ),
    HubAgent(
      id: 'w-impl',
      name: 'PackVision-support',
      workspace: '/workspace/packvision',
      role: 'worker',
      state: 'active',
      workerType: 'implementer',
      lifecycle: 'persistent',
      provider: 'openkodo',
      model: 'deepseek-v4.1-flash-1214',
    ),
  ];

  final List<WorkerTypeSummary> _workerTypes = const [
    WorkerTypeSummary(
      id: 'explorer',
      title: 'Explorer',
      summary: 'Read-only codebase and report research.',
      toolProfile: 'read_only',
      approvalMode: 'auto',
    ),
    WorkerTypeSummary(
      id: 'implementer',
      title: 'Implementer',
      summary: 'Edits code, runs tests, and prepares commits.',
      toolProfile: 'full',
      approvalMode: 'ask',
    ),
    WorkerTypeSummary(
      id: 'reviewer',
      title: 'Reviewer',
      summary: 'Reviews diffs for regressions and edge cases.',
      toolProfile: 'read_only',
      approvalMode: 'auto',
    ),
  ];

  final List<HubThreadSummary> _threads = const [
    HubThreadSummary(
      sessionId: 'thr-1',
      agentId: 'orch-1',
      title:
          'what is hub-connector_send and can you build extensions for telegram connection?',
      provider: 'openkodo',
      model: 'deepseek-v4.1-flash-1214',
      updatedAtMs: 1798040000000,
    ),
    HubThreadSummary(
      sessionId: 'thr-2',
      agentId: 'orch-1',
      title: 'hub_restarted: 1 worker run interrupted',
      provider: 'openkodo',
      model: 'deepseek-v4.1-flash-1214',
      updatedAtMs: 1798030000000,
    ),
  ];

  final List<HubTask> _tasks = const [
    HubTask(
      id: 'task-1',
      workspace: '/workspace/packvision',
      title:
          '[P1-7] Build PackVision OAuth MCP and internal Facebook Bot (no Zalo atm)',
      goal:
          'Connect product DB, Agent first_label_scan_at telemetry, billing expiry, and support inbox to PackVision-support; configure Zalo OA/ZNS templates for 24h/48h activation and 72h grace-period nudges.',
      status: 'open',
    ),
    HubTask(
      id: 'task-2',
      workspace: '/workspace/packvision',
      title: '[P1-2] Meta Business verification, App Review, and System User token',
      goal:
          'Complete Meta Business verification, submit App Review for pages_manage_posts, pages_read_engagement, leads_retrieval, and store System User token in workspace secrets.',
      status: 'open',
    ),
    HubTask(
      id: 'task-3',
      workspace: '/workspace/packvision',
      title: '[P1-5] Implement Meta Pixel + Conversions API and CRM fbclid join',
      goal:
          'Deploy Meta Pixel + server-side Conversions API (Lead, CompleteRegistration, StartTrial, Purchase) with shared event_id deduplication and fbclid capture into CRM/GA4.',
      status: 'done',
    ),
    HubTask(
      id: 'task-4',
      workspace: '/workspace/packvision',
      title: '[P1-1] Confirm live pricing, ARPU, and \$50/mo lean allocation',
      goal:
          'Confirm launch tier pricing and verify lean ad spend guardrails before enabling daily campaign sync.',
      status: 'done',
    ),
  ];

  final List<HubTrigger> _triggers = const [
    HubTrigger(
      id: 'trig-1',
      agentId: 'w-explorer',
      workspace: '/workspace/packvision',
      kind: 'cron',
      spec: '0 8 * * 1',
      prompt:
          'Run weekly PackVision content batch: read docs/growth/operations-plan.md section 5 and content/voice-guide.md, then draft 5 single-pillar Vietnamese Reel scripts.',
      enabled: true,
    ),
    HubTrigger(
      id: 'trig-2',
      agentId: 'w-impl',
      workspace: '/workspace/packvision',
      kind: 'cron',
      spec: '0 * * * *',
      prompt:
          'Run PackVision support triage: query live telemetry via packvision MCP tools and update reports/support/YYYY-MM-DD.md with CRITICAL issues first.',
      enabled: true,
    ),
    HubTrigger(
      id: 'trig-3',
      agentId: 'w-explorer',
      workspace: '/workspace/packvision',
      kind: 'cron',
      spec: '0 7 * * *',
      prompt:
          'Run daily PackVision ads and funnel audit (read-only): pull 7-day Meta Marketing API insights and actual trial/activation counts.',
      enabled: false,
    ),
  ];

  final List<HubMemory> _memories = const [
    HubMemory(
      id: 'mem-1',
      projectRoot: '/workspace/packvision',
      scope: 'workspace',
      kind: 'notice',
      title:
          'Support triage 2026-12-19 17:00 UTC: 2 zero-scan trials need a human decision',
      body:
          'Hub restart at 2026-12-20 00:22 UTC interrupted support run 1c3249123b33e16e325dd46c1d50b463 (started 17:00 UTC 12-19). Its report write had already landed: reports/support/2026-12-19.md (mtime 00:02:44), committed as 6b98dfd.\n\n'
          'Live MCP re-check at 2026-12-20 00:22 UTC (get_trial_activation_queue): under_24h=0, 24h_to_48h=1, over_48h=1, total=2.\n'
          '- 03dc1599-5461-4250-9195-2dbf637e2307 — 38.4h old, 0 stations, 0 agents, subscription_status none. Needs operator decision on what trial offer applies.\n'
          '- 50d0e385-e89b-43fa-b436-caeb0ac86eb1 — 135.6h old, 0 stations, 0 agents, active free grant to 2027-03-31. Needs human decision: rescue call or close the trial.\n\n'
          'Both are blocked on the human, not on tooling. Re-queueing hourly adds no information.',
      pinned: true,
    ),
    HubMemory(
      id: 'mem-2',
      projectRoot: '/workspace/packvision',
      scope: 'workspace',
      kind: 'progress',
      title:
          'PackVision support triage baseline and telemetry endpoints verified',
      body:
          'All read-only MCP telemetry queries returned 200 OK. Keep hourly triage focused on newly crossed 24h/48h activation thresholds.',
    ),
  ];

  final List<WorkspaceEnvEntry> _env = const [
    WorkspaceEnvEntry(
      key: 'META_SYSTEM_USER_TOKEN',
      description: 'Meta Marketing API token for daily funnel audit',
      isSecret: true,
      isSet: true,
    ),
    WorkspaceEnvEntry(
      key: 'APP_ENV',
      description: 'Runtime environment label',
      isSecret: false,
      isSet: true,
    ),
  ];

  @override
  Future<List<HubWorkspace>> listWorkspaces() async => _workspaces;

  @override
  Future<List<HubAgent>> listAgents({
    String? workspace,
    bool includeTerminated = false,
  }) async => _agents;

  @override
  Future<List<WorkerTypeSummary>> listWorkerTypes(String workspace) async =>
      _workerTypes;

  @override
  Future<List<HubRun>> listRuns({
    String? workspace,
    String? agentId,
    bool includeDismissed = false,
    String? state,
    String? origin,
    int? limit,
    int? offset,
  }) async => const [];

  @override
  Future<List<HubThreadSummary>> listAgentThreads(String agentId) async =>
      _threads;

  @override
  Future<List<HubTask>> listTasks({String? workspace}) async => _tasks;

  @override
  Future<List<HubInboxItem>> listInbox({String? workspace}) async => const [];

  @override
  Future<List<HubPermissionRequest>> listPermissionRequests({
    String? workspace,
    String? status,
  }) async => const [];

  @override
  Future<List<HubEnvRequest>> listEnvRequests({
    String? workspace,
    String? status,
  }) async => const [];

  @override
  Future<List<HubTrigger>> listTriggers({
    String? workspace,
    String? agentId,
  }) async => _triggers;

  @override
  Future<List<HubMemory>> listMemories(
    String workspace, {
    String? scope,
    String? query,
  }) async => _memories;

  @override
  Future<List<WorkspaceEnvEntry>> listWorkspaceEnv(String workspace) async =>
      _env;

  @override
  Future<ProvidersCatalog> fetchProvidersCatalog() async =>
      _sampleProvidersCatalog();

  @override
  Future<HubWorkspaceCatalog> fetchWorkspaceCatalog(String workspace) async {
    return HubWorkspaceCatalog(
      workspace: _ws,
      defaultProvider: 'openkodo',
      defaultModel: 'deepseek-v4.1-flash-1214',
      defaultEffort: 'high',
      defaultTemperature: 0.2,
      networkMode: 'allowlist',
      networkAllowlist: const [
        r'^files\.pythonhosted\.org$',
        r'^pypi\.org$',
        r'^(?:[^.]+\.)+r2\.cloudflarestorage\.com$',
      ],
      mcpServers: const [
        HubWorkspaceCatalogItem(
          name: 'packvision-telemetry',
          enabled: true,
          detail: 'Read-only station and trial telemetry',
          trustState: 'trusted',
        ),
        HubWorkspaceCatalogItem(
          name: 'meta-ads',
          enabled: true,
          detail: 'Campaign insights and pixel status',
          trustState: 'trusted',
        ),
      ],
      connectors: const [
        HubWorkspaceCatalogItem(
          name: 'telegram-notify',
          enabled: true,
          detail: 'Sends alert summaries to operator chat',
          trustState: 'trusted',
        ),
      ],
    );
  }

  @override
  Future<HubSessionEvents> fetchSessionEvents(
    String sessionId, {
    int? before,
    int? limit,
  }) async {
    return const HubSessionEvents(
      sessionId: 'thr-1',
      status: 'idle',
      provider: 'openkodo',
      model: 'deepseek-v4.1-flash-1214',
      effort: 'high',
      temperature: 0.2,
      context: {
        'contextWindowTokens': 128000,
        'estimatedTotalTokens': 54200,
      },
      metrics: AgentTurnMetrics(
        turnCount: 4,
        toolCalls: 6,
        sessionPromptTokens: 48100,
        sessionCompletionTokens: 6100,
        sessionTotalTokens: 54200,
        tokensPerSec: 64.2,
        lastTurnMs: 1840,
      ),
      entries: [
        HubTranscriptEntry(
          type: 'user',
          id: 'u1',
          text:
              'what is hub-connector_send and can you build extensions for telegram connection? if you can what should you build?',
        ),
        HubTranscriptEntry(
          type: 'assistant',
          id: 'r1',
          reasoning:
              'Checking the staged git diff and local git identity before committing the connector helper changes.',
        ),
        HubTranscriptEntry(
          type: 'toolCall',
          id: 't1',
          name: 'shell',
          args: '{"command":"git add -A && git status --short"}',
          status: 'ok',
          output: 'M  server.py\nM  connectors/README.md',
        ),
        HubTranscriptEntry(
          type: 'assistant',
          id: 'r2',
          reasoning: 'Inspecting staged diff summary.',
        ),
        HubTranscriptEntry(
          type: 'toolCall',
          id: 't2',
          name: 'shell',
          args: '{"command":"git diff --cached --stat"}',
          status: 'ok',
          output: '2 files changed, 48 insertions(+), 6 deletions(-)',
        ),
        HubTranscriptEntry(
          type: 'toolCall',
          id: 't3',
          name: 'shell',
          args: '{"command":"git config user.name; git config user.email"}',
          status: 'error',
          output: 'exit status 1',
        ),
        HubTranscriptEntry(
          type: 'toolCall',
          id: 't4',
          name: 'shell',
          args: '{"command":"git log -1 --format=\'%an <%ae>\'"}',
          status: 'ok',
          output: 'PackVision Bot <bot@packvision.xyz>',
        ),
        HubTranscriptEntry(
          type: 'toolCall',
          id: 't5',
          name: 'shell',
          args:
              '{"command":"git config --list --show-origin | grep -iE \'user\\\\.|author\'"}',
          status: 'ok',
          output: 'file:.git/config user.name=PackVision Bot',
        ),
        HubTranscriptEntry(
          type: 'toolCall',
          id: 't6',
          name: 'shell',
          args: '{"command":"git commit -q -F - <<\'EOF\'"}',
          status: 'ok',
          output: '[main 6b98dfd] Update connector bridge',
        ),
        HubTranscriptEntry(
          type: 'assistant',
          id: 'a1',
          text:
              '`hub-connector_send` delivers an outbound message through a configured workspace connector without giving workers raw credentials.\n\n'
              '### Recommended Telegram extension\n\n'
              '- **Outbound alerts**: route `sendMessage` with markdown escaping and per-chat rate limits.\n'
              '- **Approval callbacks**: map inline keyboard buttons back to `decideApproval` with a signed callback token.\n'
              '- **Audit log**: record target chat ID and status without storing the bot token in transcripts.',
        ),
      ],
    );
  }

  @override
  Future<List<HubNotification>> listNotifications() async => const [
    HubNotification(
      id: 'notif-1',
      workspace: '/workspace/packvision',
      agentId: 'w-explorer',
      agentName: 'PackVision-explorer',
      runId: 'run-1',
      state: 'completed',
      summary: 'Finished connector audit and updated README notes.',
      acknowledged: false,
    ),
    HubNotification(
      id: 'notif-2',
      workspace: '/workspace/packvision',
      agentId: 'w-impl',
      agentName: 'PackVision-support',
      runId: 'run-2',
      state: 'failed',
      summary: 'Telegram webhook retry limit reached. Needs review.',
      acknowledged: false,
    ),
  ];

  @override
  Stream<SseEvent> subscribeEvents({
    String? lastEventId,
    void Function(bool isReconnect)? onOpen,
  }) => _sse.stream;

  @override
  void close() => unawaited(_sse.close());
}

class _RichAgentApi extends AgentApiClient {
  _RichAgentApi({required super.target});

  final _sse = StreamController<SseEvent>.broadcast();

  AgentSessionSummary get _primary => const AgentSessionSummary(
    id: 'ses-1',
    title: 'Revamp desktop form controls',
    provider: 'openkodo',
    model: 'deepseek-v4.1-flash-1214',
    cwd: '/workspace/meerai',
    approvalMode: 'ask',
    status: 'idle',
  );

  AgentSessionSummary get _secondary => const AgentSessionSummary(
    id: 'ses-2',
    title: 'Fix hub workspace scroll test',
    provider: 'gemini',
    model: 'gemini-2.5-flash',
    cwd: '/workspace/meerai',
    approvalMode: 'auto',
    status: 'idle',
  );

  AgentSessionDetail get _detail => AgentSessionDetail(
    summary: _primary,
    context: const {
      'contextWindowTokens': 128000,
      'estimatedTotalTokens': 54200,
    },
    metrics: const AgentTurnMetrics(
      turnCount: 4,
      toolCalls: 6,
      sessionPromptTokens: 48100,
      sessionCompletionTokens: 6100,
      sessionTotalTokens: 54200,
      tokensPerSec: 64.2,
      lastTurnMs: 1840,
    ),
    entries: const [
      AgentTranscriptEntry(
        type: 'user',
        id: 'au1',
        turnId: 't-1',
        text:
            'Add a typed select widget matching the 36px TextField height and remove the pinned prompt header.',
      ),
      AgentTranscriptEntry(
        type: 'assistant',
        id: 'ar1',
        reasoning: 'Reviewing form tokens and timeline layout across modes.',
      ),
      AgentTranscriptEntry(
        type: 'toolCall',
        id: 'at1',
        name: 'read_file',
        args: '{"path":"meerai-desktop/lib/theme/app_theme.dart"}',
        status: 'ok',
        output: 'Read 974 lines',
      ),
      AgentTranscriptEntry(
        type: 'toolCall',
        id: 'at2',
        name: 'edit_file',
        args: '{"path":"meerai-desktop/lib/ui/widgets/select.dart"}',
        status: 'ok',
        output: 'Created widget',
      ),
      AgentTranscriptEntry(
        type: 'toolCall',
        id: 'at3',
        name: 'shell',
        args: '{"command":"flutter analyze && flutter test"}',
        status: 'ok',
        output: '50 tests passed',
      ),
      AgentTranscriptEntry(
        type: 'assistant',
        id: 'aa1',
        text:
            'Added `Select<T>` and removed the pinned prompt banner in both modes.\n\n'
            '```rust\npub fn control_height(dense: bool) -> f32 {\n    if dense { 28.0 } else { 36.0 }\n}\n```\n\n'
            'All 50 tests pass with zero analyzer issues.',
      ),
    ],
  );

  String _activeId = 'ses-1';

  @override
  Future<AgentSnapshot> fetchSnapshot() async {
    final isEmpty = _activeId == 'ses-empty';
    return AgentSnapshot(
      eventId: 1,
      activeSessionId: _activeId,
      sessions: isEmpty
          ? [_emptySummary, _primary, _secondary]
          : [_primary, _secondary],
      activeSession: isEmpty
          ? const AgentSessionDetail(summary: _emptySummary)
          : _detail,
      fileChanges: const [
        AgentFileChange(
          status: 'M',
          path: 'meerai-desktop/lib/theme/app_theme.dart',
          unstaged: true,
        ),
        AgentFileChange(
          status: 'A',
          path: 'meerai-desktop/lib/ui/widgets/select.dart',
          unstaged: true,
        ),
      ],
      hostInfo: const AgentHostInfo(
        workspaceRoot: '/workspace/meerai',
        gitBranch: 'main',
      ),
    );
  }

  static const AgentSessionSummary _emptySummary = AgentSessionSummary(
    id: 'ses-empty',
    title: 'New task',
    provider: 'openkodo',
    model: 'deepseek-v4.1-flash-1214',
    cwd: '/workspace/meerai',
    approvalMode: 'auto',
    status: 'idle',
  );

  @override
  Future<AgentSessionSummary> createSession({
    String? cwd,
    String? acpPreset,
  }) async {
    _activeId = 'ses-empty';
    return _emptySummary;
  }

  @override
  Future<AgentSessionDetail> fetchSessionDetail(String sessionId) async {
    if (sessionId == 'ses-empty') {
      return const AgentSessionDetail(summary: _emptySummary);
    }
    return _detail;
  }

  @override
  Future<ProvidersCatalog> fetchProvidersCatalog() async =>
      _sampleProvidersCatalog();

  @override
  Future<List<CommandItem>> fetchCommands() async => const [];

  @override
  Future<List<String>> listWorkspaceFiles() async => const [
    'meerai-desktop/lib/theme/app_theme.dart',
    'meerai-desktop/lib/ui/widgets/select.dart',
  ];

  @override
  Future<List<AgentFileChange>> listFileChanges() async => const [
    AgentFileChange(
      status: 'M',
      path: 'meerai-desktop/lib/theme/app_theme.dart',
      unstaged: true,
    ),
    AgentFileChange(
      status: 'A',
      path: 'meerai-desktop/lib/ui/widgets/select.dart',
      unstaged: true,
    ),
  ];

  @override
  Future<AgentFileDiff> fetchFileDiff(
    String path, {
    String status = 'M',
  }) async {
    return AgentFileDiff(
      path: path,
      status: status,
      rows: const [
        AgentDiffRow(kind: 'hunkHeader', hunkText: '-10,4 +10,5'),
        AgentDiffRow(
          kind: 'context',
          leftLineNo: 10,
          leftText: 'class ControlMetrics {',
          rightLineNo: 10,
          rightText: 'class ControlMetrics {',
        ),
        AgentDiffRow(
          kind: 'removed',
          leftLineNo: 11,
          leftText: '  static const double height = 38.0;',
        ),
        AgentDiffRow(
          kind: 'added',
          rightLineNo: 11,
          rightText: '  static const double height = 36.0;',
        ),
        AgentDiffRow(
          kind: 'added',
          rightLineNo: 12,
          rightText: '  static const double denseHeight = 28.0;',
        ),
        AgentDiffRow(
          kind: 'context',
          leftLineNo: 12,
          leftText: '}',
          rightLineNo: 13,
          rightText: '}',
        ),
      ],
      additions: 2,
      deletions: 1,
    );
  }

  @override
  Future<List<AgentStoredSession>> listSessionHistory() async => const [
    AgentStoredSession(
      id: 'ses-pv-1',
      title: 'Telegram connector audit',
      cwd: '/workspace/packvision',
      updatedAtMs: 1700000000000,
    ),
  ];

  @override
  Stream<SseEvent> subscribeEvents({
    String? lastEventId,
    void Function(bool isReconnect)? onOpen,
  }) => _sse.stream;

  @override
  void close() => unawaited(_sse.close());
}

Future<void> _settle(WidgetTester tester, [int ms = 250]) async {
  await tester.pump();
  await tester.pump(Duration(milliseconds: ms));
  await tester.pump(const Duration(milliseconds: 80));
}

Future<void> _capture(
  WidgetTester tester,
  GlobalKey rootKey,
  String screenshotDir,
  String filename,
) async {
  await tester.pump();
  if (screenshotDir.isEmpty) return;
  final boundary =
      rootKey.currentContext!.findRenderObject()! as RenderRepaintBoundary;
  final image = await boundary.toImage(pixelRatio: 2.0);
  final data = await image.toByteData(format: ui.ImageByteFormat.png);
  image.dispose();
  final dir = Directory(screenshotDir);
  if (!dir.existsSync()) {
    dir.createSync(recursive: true);
  }
  File('${dir.path}/$filename').writeAsBytesSync(data!.buffer.asUint8List());
}

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();

  const bridgePath = String.fromEnvironment('MEERAI_BRIDGE_LIB');
  const screenshotDir = String.fromEnvironment('SCREENSHOT_DIR');

  testWidgets('captures full macOS E2E desktop visual walkthrough', (
    tester,
  ) async {
    final mainWindow = WindowManager.instance.getCurrent();
    if (mainWindow != null) {
      mainWindow.title = 'Meerai';
      mainWindow.setSize(const Size(1280, 820).toNative(), false);
      mainWindow.center();
      mainWindow.show();
      mainWindow.focus();
    }

    final bridge = MeeraiRustBridge.open(
      libraryPath: bridgePath.isEmpty ? null : bridgePath,
    );
    expect(bridge.isNativeLoaded, isTrue);

    final tempDir = await Directory.systemTemp.createTemp('meerai_visual_e2e_');
    final paths = MeeraiPaths(
      configDir: '${tempDir.path}/config/meerai',
      dataDir: '${tempDir.path}/data/meerai',
    );
    final configRepo = DesktopConfigRepository(paths.desktopConfigPath);
    await configRepo.save(
      const DesktopConfig(
        themeMode: DesktopThemeMode.dark,
        activeMode: DesktopAppMode.agent,
      ),
    );

    final daemonController = DaemonController(
      paths: paths,
      apiClient: _FakeDaemonApi(),
      secretStore: _MemSecretStore(),
      lockReader: _MemLockReader(),
      processStarter: _NoopProcessStarter(),
      binaryResolver: () async => '/usr/local/bin/meerai',
      healthPollInterval: const Duration(milliseconds: 5),
    );
    await daemonController.initialize();

    final pluginManager = DesktopPluginManager(
      daemon: daemonController,
      configRepository: configRepo,
      plugins: const [],
    );
    await pluginManager.initialize();

    final requestedTab = ValueNotifier<int>(0);
    final activeMode = ValueNotifier<DesktopAppMode>(DesktopAppMode.agent);
    final rootKey = GlobalKey();

    addTearDown(() async {
      requestedTab.dispose();
      activeMode.dispose();
      pluginManager.dispose();
      daemonController.dispose();
      if (await tempDir.exists()) {
        await tempDir.delete(recursive: true);
      }
    });

    await tester.pumpWidget(
      RepaintBoundary(
        key: rootKey,
        child: MeeraiDesktopApp(
          controller: daemonController,
          requestedTabIndex: requestedTab,
          activeMode: activeMode,
          pluginManager: pluginManager,
          bridge: bridge,
          agentClientFactory: (target) => _RichAgentApi(target: target),
          hubClientFactory: (target) => _RichHubApi(target: target),
        ),
      ),
    );
    await _settle(tester, 450);

    await _capture(tester, rootKey, screenshotDir, '01_agent_chat_dark.png');

    await tester.tap(find.byKey(const Key('mode-switcher')));
    await _settle(tester, 300);
    await _capture(
      tester,
      rootKey,
      screenshotDir,
      '01b_mode_switcher_menu_dark.png',
    );
    await tester.tap(find.byKey(const Key('mode-switcher-agent')));
    await _settle(tester, 250);

    await tester.tap(find.byKey(const Key('shell-notifications-button')));
    await _settle(tester, 300);
    await _capture(
      tester,
      rootKey,
      screenshotDir,
      '01c_notifications_dark.png',
    );
    await tester.tap(find.byIcon(Icons.close).first);
    await _settle(tester, 250);

    await tester.tap(find.byKey(const Key('shell-toggle-right-rail')));
    await _settle(tester, 350);
    await _capture(
      tester,
      rootKey,
      screenshotDir,
      '02_agent_right_launcher_dark.png',
    );

    await tester.tap(find.byKey(const Key('launcher-open-diff')));
    await _settle(tester, 300);
    await tester.tap(
      find.byKey(const Key('diff-file-meerai-desktop/lib/theme/app_theme.dart')),
    );
    await _settle(tester, 350);
    await _capture(
      tester,
      rootKey,
      screenshotDir,
      '03_agent_right_diff_dark.png',
    );

    await tester.tap(find.byKey(const Key('agent-drawer-tab-terminal')));
    await _settle(tester, 600);
    await _capture(
      tester,
      rootKey,
      screenshotDir,
      '04_agent_right_terminal_dark.png',
    );

    await tester.tap(find.byKey(const Key('shell-toggle-right-rail')));
    await _settle(tester, 250);

    await tester.tap(find.byKey(const Key('agent-new-session-button')));
    await _settle(tester, 350);
    await _capture(tester, rootKey, screenshotDir, '05_agent_empty_dark.png');

    await tester.tap(find.byKey(const Key('mode-switcher')));
    await _settle(tester, 300);
    await tester.tap(find.byKey(const Key('mode-switcher-hub')));
    await _settle(tester, 450);
    await _capture(tester, rootKey, screenshotDir, '06_hub_chat_dark.png');

    await tester.tap(find.byKey(const Key('shell-search-button')));
    await _settle(tester, 300);
    await _capture(
      tester,
      rootKey,
      screenshotDir,
      '06b_hub_search_dark.png',
    );
    await tester.tap(find.byIcon(Icons.close).first);
    await _settle(tester, 250);

    await tester.tap(find.byKey(const Key('open-settings-button')));
    await _settle(tester, 350);
    await _capture(
      tester,
      rootKey,
      screenshotDir,
      '07_global_settings_general_dark.png',
    );
    await tester.tap(find.byKey(const Key('settings-nav-shortcuts')));
    await _settle(tester, 300);
    await _capture(
      tester,
      rootKey,
      screenshotDir,
      '08_global_settings_shortcuts_dark.png',
    );
    await tester.tap(find.byKey(const Key('close-settings-button')));
    await _settle(tester, 250);

    await pluginManager.setThemeMode(DesktopThemeMode.light);
    await tester.tap(find.byKey(const Key('mode-switcher')));
    await _settle(tester, 300);
    await tester.tap(find.byKey(const Key('mode-switcher-agent')));
    await _settle(tester, 450);
    await _capture(tester, rootKey, screenshotDir, '09_agent_chat_light.png');
  });
}
