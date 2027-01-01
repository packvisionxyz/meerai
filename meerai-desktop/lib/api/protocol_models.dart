import 'package:path/path.dart' as p;

import 'provider_extension.dart';

export 'provider_extension.dart';
export 'workspace_checkpoints_models.dart';

class CommandItem {
  const CommandItem({
    required this.group,
    required this.name,
    required this.args,
    required this.label,
    required this.insert,
    required this.description,
    required this.takesArg,
    this.aliasOf,
  });

  final String group;
  final String name;
  final String args;
  final String label;
  final String insert;
  final String description;
  final bool takesArg;
  final String? aliasOf;

  factory CommandItem.fromJson(Map<String, dynamic> json) {
    return CommandItem(
      group: json['group']?.toString() ?? '',
      name: json['name']?.toString() ?? '',
      args: json['args']?.toString() ?? '',
      label: json['label']?.toString() ?? '',
      insert: json['insert']?.toString() ?? '',
      description: json['description']?.toString() ?? '',
      takesArg: json['takesArg'] == true || json['takes_arg'] == true,
      aliasOf: json['aliasOf']?.toString() ?? json['alias_of']?.toString(),
    );
  }
}

class ThemeTokens {
  const ThemeTokens({
    this.background = '#090909',
    this.surface = '#111111',
    this.surfaceHigh = '#1a1a1a',
    this.text = '#f5f5f5',
    this.muted = '#999999',
    this.faint = '#8c8c8c',
    this.accent = '#2dd4bf',
    this.interactive = '#5eead4',
    this.border = '#616161',
    this.error = '#ff6467',
    this.warning = '#fbbf24',
    this.success = '#4ade80',
    this.info = '#51a2ff',
    this.diffAdded = '#4ade80',
    this.diffRemoved = '#ff6467',
    this.diffContext = '#8c8c8c',
    this.codeFunction = '#a787f6',
  });

  final String background;
  final String surface;
  final String surfaceHigh;
  final String text;
  final String muted;
  final String faint;
  final String accent;
  final String interactive;
  final String border;
  final String error;
  final String warning;
  final String success;
  final String info;
  final String diffAdded;
  final String diffRemoved;
  final String diffContext;
  final String codeFunction;

  static const ThemeTokens defaultTokens = ThemeTokens();

  bool get isDefault =>
      background.trim().toLowerCase() == defaultTokens.background &&
      surface.trim().toLowerCase() == defaultTokens.surface &&
      surfaceHigh.trim().toLowerCase() == defaultTokens.surfaceHigh &&
      text.trim().toLowerCase() == defaultTokens.text &&
      muted.trim().toLowerCase() == defaultTokens.muted &&
      faint.trim().toLowerCase() == defaultTokens.faint &&
      accent.trim().toLowerCase() == defaultTokens.accent &&
      interactive.trim().toLowerCase() == defaultTokens.interactive &&
      border.trim().toLowerCase() == defaultTokens.border &&
      error.trim().toLowerCase() == defaultTokens.error &&
      warning.trim().toLowerCase() == defaultTokens.warning &&
      success.trim().toLowerCase() == defaultTokens.success &&
      info.trim().toLowerCase() == defaultTokens.info &&
      diffAdded.trim().toLowerCase() == defaultTokens.diffAdded &&
      diffRemoved.trim().toLowerCase() == defaultTokens.diffRemoved &&
      diffContext.trim().toLowerCase() == defaultTokens.diffContext &&
      codeFunction.trim().toLowerCase() == defaultTokens.codeFunction;

  factory ThemeTokens.fromJson(Map<String, dynamic> json) {
    String pick(String camel, String snake, String fallback) {
      final raw = json[camel] ?? json[snake];
      final str = raw?.toString().trim();
      return (str != null && str.isNotEmpty) ? str : fallback;
    }

    return ThemeTokens(
      background: pick('background', 'background', defaultTokens.background),
      surface: pick('surface', 'surface', defaultTokens.surface),
      surfaceHigh: pick(
        'surfaceHigh',
        'surface_high',
        defaultTokens.surfaceHigh,
      ),
      text: pick('text', 'text', defaultTokens.text),
      muted: pick('muted', 'muted', defaultTokens.muted),
      faint: pick('faint', 'faint', defaultTokens.faint),
      accent: pick('accent', 'accent', defaultTokens.accent),
      interactive: pick(
        'interactive',
        'interactive',
        defaultTokens.interactive,
      ),
      border: pick('border', 'border', defaultTokens.border),
      error: pick('error', 'error', defaultTokens.error),
      warning: pick('warning', 'warning', defaultTokens.warning),
      success: pick('success', 'success', defaultTokens.success),
      info: pick('info', 'info', defaultTokens.info),
      diffAdded: pick('diffAdded', 'diff_added', defaultTokens.diffAdded),
      diffRemoved: pick(
        'diffRemoved',
        'diff_removed',
        defaultTokens.diffRemoved,
      ),
      diffContext: pick(
        'diffContext',
        'diff_context',
        defaultTokens.diffContext,
      ),
      codeFunction: pick(
        'codeFunction',
        'code_function',
        defaultTokens.codeFunction,
      ),
    );
  }
}

class ContextSettings {
  const ContextSettings({
    this.contextWindowTokens,
    this.verbatimWindowTurns,
    this.reasoningPruning = true,
    this.promptCaching = true,
    this.serviceTier = 'standard',
    this.effort,
    this.effortLevels = const [],
    this.temperature,
    this.raw = const {},
  });

  final int? contextWindowTokens;
  final int? verbatimWindowTurns;
  final bool reasoningPruning;
  final bool promptCaching;
  final String serviceTier;
  final String? effort;
  final List<String> effortLevels;
  final double? temperature;
  final Map<String, dynamic> raw;

  factory ContextSettings.fromJson(Map<String, dynamic> json) {
    final rawLevels = json['effortLevels'] ?? json['effort_levels'];
    return ContextSettings(
      contextWindowTokens:
          (json['contextWindowTokens'] as num?)?.toInt() ??
          (json['context_window_tokens'] as num?)?.toInt(),
      verbatimWindowTurns:
          (json['verbatimWindowTurns'] as num?)?.toInt() ??
          (json['verbatim_window_turns'] as num?)?.toInt(),
      reasoningPruning:
          json['reasoningPruning'] != false &&
          json['reasoning_pruning'] != false,
      promptCaching:
          json['promptCaching'] != false && json['prompt_caching'] != false,
      serviceTier:
          json['serviceTier']?.toString() ??
          json['service_tier']?.toString() ??
          'standard',
      effort: json['effort']?.toString(),
      effortLevels: rawLevels is List
          ? rawLevels.map((e) => e.toString()).toList(growable: false)
          : const [],
      temperature: (json['temperature'] as num?)?.toDouble(),
      raw: json,
    );
  }
}

class SessionSettings {
  const SessionSettings({this.keep, this.autoPruneDays});

  final int? keep;
  final int? autoPruneDays;

  factory SessionSettings.fromJson(Map<String, dynamic> json) {
    return SessionSettings(
      keep: (json['keep'] as num?)?.toInt(),
      autoPruneDays:
          (json['autoPruneDays'] as num?)?.toInt() ??
          (json['auto_prune_days'] as num?)?.toInt(),
    );
  }
}

class SandboxSettings {
  const SandboxSettings({
    this.requireForShell = true,
    this.requireForScripts = true,
  });

  final bool requireForShell;
  final bool requireForScripts;

  factory SandboxSettings.fromJson(Map<String, dynamic> json) {
    return SandboxSettings(
      requireForShell:
          json['requireForShell'] != false &&
          json['require_for_shell'] != false,
      requireForScripts:
          json['requireForScripts'] != false &&
          json['require_for_scripts'] != false,
    );
  }
}

class AgentSettingsSnapshot {
  const AgentSettingsSnapshot({
    this.theme = ThemeTokens.defaultTokens,
    this.context = const ContextSettings(),
    this.session = const SessionSettings(),
    this.sandbox = const SandboxSettings(),
    this.permissionsSummary = const [],
    this.configWritable = true,
  });

  final ThemeTokens theme;
  final ContextSettings context;
  final SessionSettings session;
  final SandboxSettings sandbox;
  final List<String> permissionsSummary;
  final bool configWritable;

  factory AgentSettingsSnapshot.fromJson(Map<String, dynamic> json) {
    final rawTheme = json['theme'];
    final rawContext = json['context'];
    final rawSession = json['session'];
    final rawSandbox = json['sandbox'];
    final rawPerms = json['permissionsSummary'] ?? json['permissions_summary'];
    return AgentSettingsSnapshot(
      theme: rawTheme is Map
          ? ThemeTokens.fromJson(Map<String, dynamic>.from(rawTheme))
          : ThemeTokens.defaultTokens,
      context: rawContext is Map
          ? ContextSettings.fromJson(Map<String, dynamic>.from(rawContext))
          : const ContextSettings(),
      session: rawSession is Map
          ? SessionSettings.fromJson(Map<String, dynamic>.from(rawSession))
          : const SessionSettings(),
      sandbox: rawSandbox is Map
          ? SandboxSettings.fromJson(Map<String, dynamic>.from(rawSandbox))
          : const SandboxSettings(),
      permissionsSummary: rawPerms is List
          ? rawPerms.map((e) => e.toString()).toList(growable: false)
          : const [],
      configWritable:
          json['configWritable'] == true || json['config_writable'] == true,
    );
  }
}

class AgentDefinitionInfo {
  const AgentDefinitionInfo({
    required this.id,
    this.source = '',
    this.description,
    this.model,
  });

  final String id;
  final String source;
  final String? description;
  final String? model;

  factory AgentDefinitionInfo.fromJson(Map<String, dynamic> json) {
    return AgentDefinitionInfo(
      id: json['id']?.toString() ?? '',
      source: json['source']?.toString() ?? '',
      description: json['description']?.toString(),
      model: json['model']?.toString(),
    );
  }
}

class SkillDefinitionInfo {
  const SkillDefinitionInfo({
    required this.id,
    this.source = '',
    this.description,
  });

  final String id;
  final String source;
  final String? description;

  factory SkillDefinitionInfo.fromJson(Map<String, dynamic> json) {
    return SkillDefinitionInfo(
      id: json['id']?.toString() ?? '',
      source: json['source']?.toString() ?? '',
      description: json['description']?.toString(),
    );
  }
}

class AgentTurnMetrics {
  const AgentTurnMetrics({
    this.turnCount = 0,
    this.toolCalls = 0,
    this.sessionPromptTokens = 0,
    this.sessionCompletionTokens = 0,
    this.sessionTotalTokens = 0,
    this.lastTurnMs,
    this.tokensPerSec,
  });

  final int turnCount;
  final int toolCalls;
  final int sessionPromptTokens;
  final int sessionCompletionTokens;
  final int sessionTotalTokens;
  final int? lastTurnMs;
  final double? tokensPerSec;

  factory AgentTurnMetrics.fromJson(Map<String, dynamic> json) {
    return AgentTurnMetrics(
      turnCount:
          (json['turnCount'] as num?)?.toInt() ??
          (json['turn_count'] as num?)?.toInt() ??
          0,
      toolCalls:
          (json['toolCalls'] as num?)?.toInt() ??
          (json['tool_calls'] as num?)?.toInt() ??
          0,
      sessionPromptTokens:
          (json['sessionPromptTokens'] as num?)?.toInt() ??
          (json['session_prompt_tokens'] as num?)?.toInt() ??
          0,
      sessionCompletionTokens:
          (json['sessionCompletionTokens'] as num?)?.toInt() ??
          (json['session_completion_tokens'] as num?)?.toInt() ??
          0,
      sessionTotalTokens:
          (json['sessionTotalTokens'] as num?)?.toInt() ??
          (json['session_total_tokens'] as num?)?.toInt() ??
          0,
      lastTurnMs:
          (json['lastTurnMs'] as num?)?.toInt() ??
          (json['last_turn_ms'] as num?)?.toInt(),
      tokensPerSec:
          (json['tokensPerSec'] as num?)?.toDouble() ??
          (json['tokens_per_sec'] as num?)?.toDouble(),
    );
  }
}

class AgentSessionSummary {
  const AgentSessionSummary({
    required this.id,
    this.title,
    this.model,
    this.provider,
    this.cwd,
    this.approvalMode = 'ask',
    this.status = 'idle',
    this.effort,
    this.temperature,
    this.activeTool,
    this.activeTurnId,
    this.turnStartedAtMs = 0,
    this.transient = false,
    this.backendType = 'native',
    this.acpPreset,
    this.updatedAtMs = 0,
  });

  final String id;
  final String? title;
  final String? model;
  final String? provider;
  final String? cwd;
  final String approvalMode;
  final String status;
  final String? effort;
  final double? temperature;
  final String? activeTool;
  final String? activeTurnId;
  final int turnStartedAtMs;
  final bool transient;
  final String backendType;
  final String? acpPreset;
  final int updatedAtMs;

  AgentSessionSummary copyWith({
    String? id,
    String? title,
    String? model,
    String? provider,
    String? cwd,
    String? approvalMode,
    String? status,
    String? effort,
    double? temperature,
    String? activeTool,
    String? activeTurnId,
    int? turnStartedAtMs,
    bool? transient,
    String? backendType,
    String? acpPreset,
    int? updatedAtMs,
  }) {
    return AgentSessionSummary(
      id: id ?? this.id,
      title: title ?? this.title,
      model: model ?? this.model,
      provider: provider ?? this.provider,
      cwd: cwd ?? this.cwd,
      approvalMode: approvalMode ?? this.approvalMode,
      status: status ?? this.status,
      effort: effort ?? this.effort,
      temperature: temperature ?? this.temperature,
      activeTool: activeTool ?? this.activeTool,
      activeTurnId: activeTurnId ?? this.activeTurnId,
      turnStartedAtMs: turnStartedAtMs ?? this.turnStartedAtMs,
      transient: transient ?? this.transient,
      backendType: backendType ?? this.backendType,
      acpPreset: acpPreset ?? this.acpPreset,
      updatedAtMs: updatedAtMs ?? this.updatedAtMs,
    );
  }

  factory AgentSessionSummary.fromJson(Map<String, dynamic> json) {
    final rawEffort = json['effort'];
    final effortStr = rawEffort is String
        ? rawEffort
        : (rawEffort is Map ? rawEffort['level']?.toString() : null);
    final rawStatus = json['status'];
    final statusStr = rawStatus is String
        ? rawStatus
        : (rawStatus is Map ? rawStatus['type']?.toString() : 'idle');
    final rawBackend = json['backend'];
    String backendType = 'native';
    String? acpPreset;
    if (rawBackend is Map) {
      backendType = rawBackend['type']?.toString() ?? 'native';
      final data = rawBackend['data'];
      if (data is Map) {
        acpPreset = data['preset']?.toString();
      }
    }
    return AgentSessionSummary(
      id: json['id']?.toString() ?? '',
      title: json['title']?.toString(),
      model: json['model']?.toString(),
      provider: json['provider']?.toString(),
      cwd: json['cwd']?.toString(),
      approvalMode:
          json['approvalMode']?.toString() ??
          json['approval_mode']?.toString() ??
          'ask',
      status: statusStr ?? 'idle',
      effort: effortStr,
      temperature: (json['temperature'] as num?)?.toDouble(),
      activeTool:
          json['activeTool']?.toString() ?? json['active_tool']?.toString(),
      activeTurnId:
          json['activeTurnId']?.toString() ??
          json['active_turn_id']?.toString(),
      turnStartedAtMs:
          (json['turnStartedAtMs'] as num?)?.toInt() ??
          (json['turn_started_at_ms'] as num?)?.toInt() ??
          0,
      transient: json['transient'] == true,
      backendType: backendType,
      acpPreset: acpPreset,
      updatedAtMs:
          (json['updatedAtMs'] as num?)?.toInt() ??
          (json['updated_at_ms'] as num?)?.toInt() ??
          0,
    );
  }
}

class AgentUnifiedLine {
  const AgentUnifiedLine({required this.kind, required this.text});

  final String kind;
  final String text;

  factory AgentUnifiedLine.fromJson(Map<String, dynamic> json) {
    return AgentUnifiedLine(
      kind: json['kind']?.toString() ?? 'context',
      text: json['text']?.toString() ?? '',
    );
  }
}

class AgentTranscriptEntry {
  const AgentTranscriptEntry({
    required this.type,
    required this.id,
    this.turnId,
    this.text = '',
    this.reasoning = '',
    this.name,
    this.args = '',
    this.status,
    this.output,
    this.editDiff = const [],
    this.atMs = 0,
    this.agent,
    this.report,
    this.childSessionId,
    this.model,
    this.stepsUsed,
    this.maxSteps,
    this.activeTool,
    this.questions = const [],
    this.answers = const [],
    this.resolved = false,
  });

  final String type;
  final String id;
  final String? turnId;
  final String text;
  final String reasoning;
  final String? name;
  final String args;
  final String? status;
  final String? output;
  final List<AgentUnifiedLine> editDiff;
  final int atMs;
  final String? agent;
  final String? report;
  final String? childSessionId;
  final String? model;
  final int? stepsUsed;
  final int? maxSteps;
  final String? activeTool;
  final List<Map<String, dynamic>> questions;
  final List<Map<String, dynamic>> answers;
  final bool resolved;

  factory AgentTranscriptEntry.fromJson(Map<String, dynamic> json) {
    final type = json['type']?.toString() ?? 'system';
    final rawData = json['data'];
    final data = rawData is Map ? Map<String, dynamic>.from(rawData) : json;
    final rawDiff = data['editDiff'] ?? data['edit_diff'];
    final rawQuestions = data['questions'];
    final rawAnswers = data['answers'];
    return AgentTranscriptEntry(
      type: type,
      id: data['id']?.toString() ?? '',
      turnId: data['turnId']?.toString() ?? data['turn_id']?.toString(),
      text: data['text']?.toString() ?? data['message']?.toString() ?? '',
      reasoning: data['reasoning']?.toString() ?? '',
      name:
          data['name']?.toString() ??
          data['agentType']?.toString() ??
          data['agent']?.toString(),
      args: data['args']?.toString() ?? '',
      status: data['status']?.toString(),
      output: data['output']?.toString(),
      editDiff: rawDiff is List
          ? rawDiff
                .whereType<Map>()
                .map(
                  (e) =>
                      AgentUnifiedLine.fromJson(Map<String, dynamic>.from(e)),
                )
                .toList(growable: false)
          : const [],
      atMs:
          (data['atMs'] as num?)?.toInt() ??
          (data['at_ms'] as num?)?.toInt() ??
          0,
      agent: data['agent']?.toString(),
      report: data['report']?.toString(),
      childSessionId:
          data['childSessionId']?.toString() ??
          data['child_session_id']?.toString(),
      model: data['model']?.toString(),
      stepsUsed:
          (data['stepsUsed'] as num?)?.toInt() ??
          (data['steps_used'] as num?)?.toInt(),
      maxSteps:
          (data['maxSteps'] as num?)?.toInt() ??
          (data['max_steps'] as num?)?.toInt(),
      activeTool:
          data['activeTool']?.toString() ?? data['active_tool']?.toString(),
      questions: rawQuestions is List
          ? rawQuestions
                .whereType<Map>()
                .map((e) => Map<String, dynamic>.from(e))
                .toList(growable: false)
          : const [],
      answers: rawAnswers is List
          ? rawAnswers
                .whereType<Map>()
                .map((e) => Map<String, dynamic>.from(e))
                .toList(growable: false)
          : const [],
      resolved: data['resolved'] == true,
    );
  }
}

class AgentApprovalRequest {
  const AgentApprovalRequest({
    required this.requestId,
    required this.turnId,
    required this.kind,
    required this.title,
    required this.detail,
    this.effect,
  });

  final String requestId;
  final String turnId;
  final String kind;
  final String title;
  final String detail;
  final String? effect;

  factory AgentApprovalRequest.fromJson(Map<String, dynamic> json) {
    return AgentApprovalRequest(
      requestId:
          json['requestId']?.toString() ?? json['request_id']?.toString() ?? '',
      turnId: json['turnId']?.toString() ?? json['turn_id']?.toString() ?? '',
      kind: json['kind']?.toString() ?? 'toolCall',
      title: json['title']?.toString() ?? 'Approval required',
      detail: json['detail']?.toString() ?? '',
      effect: json['effect']?.toString(),
    );
  }
}

class AgentQuestionRequest {
  const AgentQuestionRequest({
    required this.requestId,
    required this.turnId,
    this.questions = const [],
  });

  final String requestId;
  final String turnId;
  final List<HubQuestionPrompt> questions;

  factory AgentQuestionRequest.fromJson(Map<String, dynamic> json) {
    final rawQuestions = json['questions'];
    return AgentQuestionRequest(
      requestId:
          json['requestId']?.toString() ?? json['request_id']?.toString() ?? '',
      turnId: json['turnId']?.toString() ?? json['turn_id']?.toString() ?? '',
      questions: rawQuestions is List
          ? rawQuestions
                .whereType<Map>()
                .map(
                  (e) =>
                      HubQuestionPrompt.fromJson(Map<String, dynamic>.from(e)),
                )
                .toList(growable: false)
          : const [],
    );
  }
}

class AgentSessionDetail {
  const AgentSessionDetail({
    required this.summary,
    this.entries = const [],
    this.streamingText = '',
    this.streamingReasoning = '',
    this.pendingApprovals = const [],
    this.pendingQuestions = const [],
    this.usage = const {},
    this.metrics = const AgentTurnMetrics(),
    this.context,
    this.loopState,
  });

  final AgentSessionSummary summary;
  final List<AgentTranscriptEntry> entries;
  final String streamingText;
  final String streamingReasoning;
  final List<AgentApprovalRequest> pendingApprovals;
  final List<AgentQuestionRequest> pendingQuestions;
  final Map<String, dynamic> usage;
  final AgentTurnMetrics metrics;
  final Map<String, dynamic>? context;
  final Map<String, dynamic>? loopState;

  AgentSessionDetail copyWith({
    AgentSessionSummary? summary,
    List<AgentTranscriptEntry>? entries,
    String? streamingText,
    String? streamingReasoning,
    List<AgentApprovalRequest>? pendingApprovals,
    List<AgentQuestionRequest>? pendingQuestions,
    Map<String, dynamic>? usage,
    AgentTurnMetrics? metrics,
    Map<String, dynamic>? context,
    Map<String, dynamic>? loopState,
  }) {
    return AgentSessionDetail(
      summary: summary ?? this.summary,
      entries: entries ?? this.entries,
      streamingText: streamingText ?? this.streamingText,
      streamingReasoning: streamingReasoning ?? this.streamingReasoning,
      pendingApprovals: pendingApprovals ?? this.pendingApprovals,
      pendingQuestions: pendingQuestions ?? this.pendingQuestions,
      usage: usage ?? this.usage,
      metrics: metrics ?? this.metrics,
      context: context ?? this.context,
      loopState: loopState ?? this.loopState,
    );
  }

  factory AgentSessionDetail.fromJson(Map<String, dynamic> json) {
    final rawSummary = json['summary'];
    final rawEntries = json['entries'];
    final rawApprovals = json['pendingApprovals'] ?? json['pending_approvals'];
    final rawQuestions = json['pendingQuestions'] ?? json['pending_questions'];
    final rawUsage = json['usage'];
    final rawMetrics = json['metrics'];
    final rawContext = json['context'];
    final rawLoop = json['loopState'] ?? json['loop_state'];
    return AgentSessionDetail(
      summary: rawSummary is Map
          ? AgentSessionSummary.fromJson(Map<String, dynamic>.from(rawSummary))
          : const AgentSessionSummary(id: ''),
      entries: rawEntries is List
          ? rawEntries
                .whereType<Map>()
                .map(
                  (e) => AgentTranscriptEntry.fromJson(
                    Map<String, dynamic>.from(e),
                  ),
                )
                .toList(growable: false)
          : const [],
      streamingText:
          json['streamingText']?.toString() ??
          json['streaming_text']?.toString() ??
          '',
      streamingReasoning:
          json['streamingReasoning']?.toString() ??
          json['streaming_reasoning']?.toString() ??
          '',
      pendingApprovals: rawApprovals is List
          ? rawApprovals
                .whereType<Map>()
                .map(
                  (e) => AgentApprovalRequest.fromJson(
                    Map<String, dynamic>.from(e),
                  ),
                )
                .toList(growable: false)
          : const [],
      pendingQuestions: rawQuestions is List
          ? rawQuestions
                .whereType<Map>()
                .map(
                  (e) => AgentQuestionRequest.fromJson(
                    Map<String, dynamic>.from(e),
                  ),
                )
                .toList(growable: false)
          : const [],
      usage: rawUsage is Map ? Map<String, dynamic>.from(rawUsage) : const {},
      metrics: rawMetrics is Map
          ? AgentTurnMetrics.fromJson(Map<String, dynamic>.from(rawMetrics))
          : const AgentTurnMetrics(),
      context: rawContext is Map ? Map<String, dynamic>.from(rawContext) : null,
      loopState: rawLoop is Map ? Map<String, dynamic>.from(rawLoop) : null,
    );
  }
}

class AgentFileChange {
  const AgentFileChange({
    required this.status,
    required this.path,
    this.staged = false,
    this.unstaged = false,
  });

  final String status;
  final String path;
  final bool staged;
  final bool unstaged;

  factory AgentFileChange.fromJson(Map<String, dynamic> json) {
    return AgentFileChange(
      status: json['status']?.toString() ?? 'M',
      path: json['path']?.toString() ?? '',
      staged: json['staged'] == true,
      unstaged: json['unstaged'] == true,
    );
  }
}

class AgentDiffRow {
  const AgentDiffRow({
    required this.kind,
    this.hunkText,
    this.leftLineNo,
    this.leftText,
    this.rightLineNo,
    this.rightText,
  });

  final String kind;
  final String? hunkText;
  final int? leftLineNo;
  final String? leftText;
  final int? rightLineNo;
  final String? rightText;

  factory AgentDiffRow.fromJson(Map<String, dynamic> json) {
    final rawKind = json['kind'];
    final String kind;
    String? hunkText;
    if (rawKind is Map) {
      kind = rawKind['type']?.toString() ?? 'context';
      final data = rawKind['data'];
      if (data is Map) {
        hunkText = data['text']?.toString();
      }
    } else {
      kind = rawKind?.toString() ?? 'context';
    }
    final left = json['left'] is Map
        ? Map<String, dynamic>.from(json['left'] as Map)
        : null;
    final right = json['right'] is Map
        ? Map<String, dynamic>.from(json['right'] as Map)
        : null;
    return AgentDiffRow(
      kind: kind,
      hunkText: hunkText,
      leftLineNo:
          (left?['lineNo'] as num?)?.toInt() ??
          (left?['line_no'] as num?)?.toInt(),
      leftText: left?['text']?.toString(),
      rightLineNo:
          (right?['lineNo'] as num?)?.toInt() ??
          (right?['line_no'] as num?)?.toInt(),
      rightText: right?['text']?.toString(),
    );
  }
}

class AgentFileDiff {
  const AgentFileDiff({
    required this.path,
    required this.status,
    this.additions = 0,
    this.deletions = 0,
    this.rows = const [],
  });

  final String path;
  final String status;
  final int additions;
  final int deletions;
  final List<AgentDiffRow> rows;

  factory AgentFileDiff.fromJson(Map<String, dynamic> json) {
    final rawRows = json['rows'];
    return AgentFileDiff(
      path: json['path']?.toString() ?? '',
      status: json['status']?.toString() ?? 'M',
      additions: (json['additions'] as num?)?.toInt() ?? 0,
      deletions: (json['deletions'] as num?)?.toInt() ?? 0,
      rows: rawRows is List
          ? rawRows
                .whereType<Map>()
                .map((e) => AgentDiffRow.fromJson(Map<String, dynamic>.from(e)))
                .toList(growable: false)
          : const [],
    );
  }
}

class AgentMcpServer {
  const AgentMcpServer({
    required this.name,
    required this.kind,
    this.enabled = false,
    this.status = '',
    this.tools = const [],
    this.detail,
  });

  final String name;
  final String kind;
  final bool enabled;
  final String status;
  final List<String> tools;
  final String? detail;

  factory AgentMcpServer.fromJson(Map<String, dynamic> json) {
    final rawTools = json['tools'];
    return AgentMcpServer(
      name: json['name']?.toString() ?? '',
      kind: json['kind']?.toString() ?? '',
      enabled: json['enabled'] == true,
      status: json['status']?.toString() ?? '',
      tools: rawTools is List
          ? rawTools.map((e) => e.toString()).toList(growable: false)
          : const [],
      detail: json['detail']?.toString(),
    );
  }
}

class AgentAcpPreset {
  const AgentAcpPreset({
    required this.id,
    required this.label,
    required this.command,
  });

  final String id;
  final String label;
  final String command;

  factory AgentAcpPreset.fromJson(Map<String, dynamic> json) {
    final id = json['id']?.toString() ?? '';
    return AgentAcpPreset(
      id: id,
      label: json['label']?.toString() ?? id,
      command: json['command']?.toString() ?? '',
    );
  }
}

class AgentHostInfo {
  const AgentHostInfo({
    required this.workspaceRoot,
    this.gitBranch,
    this.acpPresets = const [],
    this.agents = const [],
    this.skills = const [],
    this.mcpServers = const [],
    this.hooksCount = 0,
    this.updateAvailable,
    this.settings = const AgentSettingsSnapshot(),
  });

  final String workspaceRoot;
  final String? gitBranch;
  final List<AgentAcpPreset> acpPresets;
  final List<AgentDefinitionInfo> agents;
  final List<SkillDefinitionInfo> skills;
  final List<AgentMcpServer> mcpServers;
  final int hooksCount;
  final String? updateAvailable;
  final AgentSettingsSnapshot settings;

  AgentHostInfo copyWith({
    String? workspaceRoot,
    String? gitBranch,
    List<AgentAcpPreset>? acpPresets,
    List<AgentDefinitionInfo>? agents,
    List<SkillDefinitionInfo>? skills,
    List<AgentMcpServer>? mcpServers,
    int? hooksCount,
    String? updateAvailable,
    AgentSettingsSnapshot? settings,
  }) {
    return AgentHostInfo(
      workspaceRoot: workspaceRoot ?? this.workspaceRoot,
      gitBranch: gitBranch ?? this.gitBranch,
      acpPresets: acpPresets ?? this.acpPresets,
      agents: agents ?? this.agents,
      skills: skills ?? this.skills,
      mcpServers: mcpServers ?? this.mcpServers,
      hooksCount: hooksCount ?? this.hooksCount,
      updateAvailable: updateAvailable ?? this.updateAvailable,
      settings: settings ?? this.settings,
    );
  }

  factory AgentHostInfo.fromJson(Map<String, dynamic> json) {
    final rawAcpPresets = json['acpPresets'] ?? json['acp_presets'];
    final rawServers = json['mcpServers'] ?? json['mcp_servers'];
    final rawAgents = json['agents'];
    final rawSkills = json['skills'];
    final rawSettings = json['settings'];
    return AgentHostInfo(
      workspaceRoot:
          json['workspaceRoot']?.toString() ??
          json['workspace_root']?.toString() ??
          '',
      gitBranch:
          json['gitBranch']?.toString() ?? json['git_branch']?.toString(),
      acpPresets: rawAcpPresets is List
          ? rawAcpPresets
                .whereType<Map>()
                .map(
                  (e) => AgentAcpPreset.fromJson(Map<String, dynamic>.from(e)),
                )
                .toList(growable: false)
          : const [],
      agents: rawAgents is List
          ? rawAgents
                .whereType<Map>()
                .map(
                  (e) => AgentDefinitionInfo.fromJson(
                    Map<String, dynamic>.from(e),
                  ),
                )
                .toList(growable: false)
          : const [],
      skills: rawSkills is List
          ? rawSkills
                .whereType<Map>()
                .map(
                  (e) => SkillDefinitionInfo.fromJson(
                    Map<String, dynamic>.from(e),
                  ),
                )
                .toList(growable: false)
          : const [],
      mcpServers: rawServers is List
          ? rawServers
                .whereType<Map>()
                .map(
                  (e) => AgentMcpServer.fromJson(Map<String, dynamic>.from(e)),
                )
                .toList(growable: false)
          : const [],
      hooksCount:
          (json['hooksCount'] as num?)?.toInt() ??
          (json['hooks_count'] as num?)?.toInt() ??
          0,
      updateAvailable:
          json['updateAvailable']?.toString() ??
          json['update_available']?.toString(),
      settings: rawSettings is Map
          ? AgentSettingsSnapshot.fromJson(
              Map<String, dynamic>.from(rawSettings),
            )
          : const AgentSettingsSnapshot(),
    );
  }
}

class AgentMemory {
  const AgentMemory({
    required this.id,
    required this.projectRoot,
    required this.kind,
    required this.title,
    required this.body,
    this.pinned = false,
  });

  final String id;
  final String projectRoot;
  final String kind;
  final String title;
  final String body;
  final bool pinned;

  factory AgentMemory.fromJson(Map<String, dynamic> json) {
    return AgentMemory(
      id: json['id']?.toString() ?? '',
      projectRoot:
          json['projectRoot']?.toString() ??
          json['project_root']?.toString() ??
          '',
      kind: json['kind']?.toString() ?? 'fact',
      title: json['title']?.toString() ?? '',
      body: json['body']?.toString() ?? '',
      pinned: json['pinned'] == true,
    );
  }
}

class AgentStoredSession {
  const AgentStoredSession({
    required this.id,
    this.title,
    this.model,
    this.cwd,
    this.isOpen = false,
    this.updatedAtMs = 0,
  });

  final String id;
  final String? title;
  final String? model;
  final String? cwd;
  final bool isOpen;
  final int updatedAtMs;

  factory AgentStoredSession.fromJson(Map<String, dynamic> json) {
    return AgentStoredSession(
      id: json['id']?.toString() ?? '',
      title: json['title']?.toString(),
      model: json['model']?.toString(),
      cwd: json['cwd']?.toString(),
      isOpen: json['isOpen'] == true || json['is_open'] == true,
      updatedAtMs:
          (json['updatedAtMs'] as num?)?.toInt() ??
          (json['updated_at_ms'] as num?)?.toInt() ??
          0,
    );
  }
}

class AgentSnapshot {
  const AgentSnapshot({
    this.eventId = 0,
    this.activeSessionId,
    this.sessions = const [],
    this.activeSession,
    this.fileChanges = const [],
    this.hostInfo,
    this.raw = const {},
  });

  final int eventId;
  final String? activeSessionId;
  final List<AgentSessionSummary> sessions;
  final AgentSessionDetail? activeSession;
  final List<AgentFileChange> fileChanges;
  final AgentHostInfo? hostInfo;
  final Map<String, dynamic> raw;

  AgentSnapshot copyWith({
    int? eventId,
    String? activeSessionId,
    List<AgentSessionSummary>? sessions,
    AgentSessionDetail? activeSession,
    List<AgentFileChange>? fileChanges,
    AgentHostInfo? hostInfo,
    Map<String, dynamic>? raw,
  }) {
    return AgentSnapshot(
      eventId: eventId ?? this.eventId,
      activeSessionId: activeSessionId ?? this.activeSessionId,
      sessions: sessions ?? this.sessions,
      activeSession: activeSession ?? this.activeSession,
      fileChanges: fileChanges ?? this.fileChanges,
      hostInfo: hostInfo ?? this.hostInfo,
      raw: raw ?? this.raw,
    );
  }

  factory AgentSnapshot.fromJson(Map<String, dynamic> json) {
    final rawSessions = json['sessions'];
    final sessions = rawSessions is List
        ? rawSessions
              .whereType<Map>()
              .map(
                (e) =>
                    AgentSessionSummary.fromJson(Map<String, dynamic>.from(e)),
              )
              .toList(growable: false)
        : const <AgentSessionSummary>[];
    final rawActive = json['activeSession'] ?? json['active_session'];
    final rawChanges = json['fileChanges'] ?? json['file_changes'];
    final rawHost = json['hostInfo'] ?? json['host_info'];
    return AgentSnapshot(
      eventId:
          (json['eventId'] as num?)?.toInt() ??
          (json['event_id'] as num?)?.toInt() ??
          0,
      activeSessionId:
          json['activeSessionId']?.toString() ??
          json['active_session_id']?.toString(),
      sessions: sessions,
      activeSession: rawActive is Map
          ? AgentSessionDetail.fromJson(Map<String, dynamic>.from(rawActive))
          : null,
      fileChanges: rawChanges is List
          ? rawChanges
                .whereType<Map>()
                .map(
                  (e) => AgentFileChange.fromJson(Map<String, dynamic>.from(e)),
                )
                .toList(growable: false)
          : const [],
      hostInfo: rawHost is Map
          ? AgentHostInfo.fromJson(Map<String, dynamic>.from(rawHost))
          : null,
      raw: json,
    );
  }
}

String? normalizeEffortWire(String? raw) {
  if (raw == null) return null;
  final compact = raw.trim().toLowerCase().replaceAll(RegExp(r'[\s_-]+'), '');
  if (compact.isEmpty) return null;
  return switch (compact) {
    'minimal' || 'low' => 'low',
    'mid' || 'medium' => 'medium',
    'high' => 'high',
    'xhigh' || 'extrahigh' => 'extrahigh',
    'max' || 'maximum' => 'max',
    _ => compact,
  };
}

class HubWorkspaceDiscovery {
  const HubWorkspaceDiscovery({
    this.mcpTrust = 'absent',
    this.hooksTrust = 'absent',
    this.toolsTrust = 'absent',
    this.cronsTrust = 'absent',
    this.connectorsTrust = 'absent',
    this.hubYmlTrust = 'absent',
    this.hasAgentsMd = false,
    this.hasInstructionsMd = false,
    this.hasSettingsYml = false,
    this.hasConfigJsonc = false,
    this.agentDefinitions = const [],
    this.skills = const [],
    this.warnings = const [],
  });

  final String mcpTrust;
  final String hooksTrust;
  final String toolsTrust;
  final String cronsTrust;
  final String connectorsTrust;
  final String hubYmlTrust;
  final bool hasAgentsMd;
  final bool hasInstructionsMd;
  final bool hasSettingsYml;
  final bool hasConfigJsonc;
  final List<String> agentDefinitions;
  final List<String> skills;
  final List<String> warnings;

  factory HubWorkspaceDiscovery.fromJson(Map<String, dynamic> json) {
    final rawWarnings = json['warnings'];
    final rawDefs = json['agent_definitions'];
    final rawSkills = json['skills'];
    return HubWorkspaceDiscovery(
      mcpTrust: json['mcp_trust']?.toString() ?? 'absent',
      hooksTrust: json['hooks_trust']?.toString() ?? 'absent',
      toolsTrust: json['tools_trust']?.toString() ?? 'absent',
      cronsTrust: json['crons_trust']?.toString() ?? 'absent',
      connectorsTrust: json['connectors_trust']?.toString() ?? 'absent',
      hubYmlTrust: json['hub_yml_trust']?.toString() ?? 'absent',
      hasAgentsMd: json['has_agents_md'] == true,
      hasInstructionsMd: json['has_instructions_md'] == true,
      hasSettingsYml: json['has_settings_yml'] == true,
      hasConfigJsonc: json['has_config_jsonc'] == true,
      agentDefinitions: rawDefs is List
          ? rawDefs.map((e) => e.toString()).toList(growable: false)
          : const [],
      skills: rawSkills is List
          ? rawSkills.map((e) => e.toString()).toList(growable: false)
          : const [],
      warnings: rawWarnings is List
          ? rawWarnings.map((e) => e.toString()).toList(growable: false)
          : const [],
    );
  }
}

class HubWorkspaceSkill {
  const HubWorkspaceSkill({
    required this.id,
    this.source = '',
    this.description = '',
    this.relPath = '',
    this.modelInvocable = true,
  });

  final String id;
  final String source;
  final String description;
  final String relPath;
  final bool modelInvocable;

  factory HubWorkspaceSkill.fromJson(Map<String, dynamic> json) {
    return HubWorkspaceSkill(
      id: json['id']?.toString() ?? '',
      source: json['source']?.toString() ?? '',
      description: json['description']?.toString() ?? '',
      relPath: json['rel_path']?.toString() ?? '',
      modelInvocable: json['model_invocable'] != false,
    );
  }
}

class HubWorkspaceDir {
  const HubWorkspaceDir({required this.path, this.permission = 'read'});

  final String path;
  final String permission;

  factory HubWorkspaceDir.fromJson(Object? raw) {
    if (raw is Map) {
      final map = Map<String, dynamic>.from(raw);
      return HubWorkspaceDir(
        path: map['path']?.toString() ?? '',
        permission: map['permission']?.toString() ?? 'read',
      );
    }
    return HubWorkspaceDir(path: raw?.toString() ?? '');
  }
}

class HubWorkspace {
  const HubWorkspace({
    required this.workspace,
    required this.name,
    this.state = 'active',
    this.defaultProvider,
    this.defaultModel,
    this.defaultEffort,
    this.defaultTemperature,
    this.maxCostUsd,
    this.costWindow = 'lifetime',
    this.dirs = const [],
    this.orchestrator,
    this.workerCount = 0,
    this.runningRuns = 0,
    this.failedRuns = 0,
    this.dispatchHeld = false,
    this.autoCommit = true,
    this.discovery,
  });

  final String workspace;
  final String name;
  final String state;
  final String? defaultProvider;
  final String? defaultModel;
  final String? defaultEffort;
  final double? defaultTemperature;
  final double? maxCostUsd;
  final String costWindow;
  final List<HubWorkspaceDir> dirs;
  final HubAgent? orchestrator;
  final int workerCount;
  final int runningRuns;
  final int failedRuns;
  final bool dispatchHeld;
  final bool autoCommit;
  final HubWorkspaceDiscovery? discovery;

  factory HubWorkspace.fromJson(Map<String, dynamic> json) {
    final path =
        json['workspace']?.toString() ?? json['path']?.toString() ?? '';
    final explicitName = json['name']?.toString().trim();
    final derivedName = (explicitName != null && explicitName.isNotEmpty)
        ? explicitName
        : (path.isEmpty ? 'Workspace' : p.basename(path));
    final rawOrch = json['orchestrator'];
    final rawDiscovery = json['discovery'];
    final rawDirs = json['dirs'];
    return HubWorkspace(
      workspace: path,
      name: derivedName.isEmpty ? path : derivedName,
      state: json['state']?.toString() ?? 'active',
      defaultProvider:
          json['default_provider']?.toString() ??
          json['orchestrator_provider']?.toString(),
      defaultModel:
          json['default_model']?.toString() ??
          json['orchestrator_model']?.toString(),
      defaultEffort: normalizeEffortWire(json['default_effort']?.toString()),
      defaultTemperature: (json['default_temperature'] as num?)?.toDouble(),
      maxCostUsd: (json['max_cost_usd'] as num?)?.toDouble(),
      costWindow: json['cost_window']?.toString() ?? 'lifetime',
      dirs: rawDirs is List
          ? rawDirs
                .map(HubWorkspaceDir.fromJson)
                .where((d) => d.path.isNotEmpty)
                .toList(growable: false)
          : const [],
      orchestrator: rawOrch is Map
          ? HubAgent.fromJson(Map<String, dynamic>.from(rawOrch))
          : null,
      workerCount: (json['worker_count'] as num?)?.toInt() ?? 0,
      runningRuns: (json['running_runs'] as num?)?.toInt() ?? 0,
      failedRuns: (json['failed_runs'] as num?)?.toInt() ?? 0,
      dispatchHeld: json['dispatch_held'] == true,
      autoCommit: json['auto_commit'] != false,
      discovery: rawDiscovery is Map
          ? HubWorkspaceDiscovery.fromJson(
              Map<String, dynamic>.from(rawDiscovery),
            )
          : null,
    );
  }
}

class HubWorkspaceCatalogItem {
  const HubWorkspaceCatalogItem({
    required this.name,
    this.enabled = false,
    this.detail = '',
    this.trustState,
  });

  final String name;
  final bool enabled;
  final String detail;
  final String? trustState;
}

class HubWorkspaceCatalog {
  const HubWorkspaceCatalog({
    required this.workspace,
    this.defaultProvider,
    this.defaultModel,
    this.defaultEffort,
    this.defaultTemperature,
    this.maxCostUsd,
    this.costWindow = 'lifetime',
    this.networkMode = 'deny',
    this.networkAllowlist = const [],
    this.dispatchHeld = false,
    this.autoCommit = true,
    this.mcpServers = const [],
    this.connectors = const [],
    this.connectorPacks = const [],
    this.tools = const [],
    this.subagents = const [],
    this.externalDirs = const [],
    this.dirEntries = const [],
    this.envVars = const [],
    this.warnings = const [],
    this.rawMcpServers = const [],
    this.rawConnectors = const [],
    this.rawConnectorPacks = const [],
    this.rawTools = const [],
    this.rawSubagents = const [],
  });

  final String workspace;
  final String? defaultProvider;
  final String? defaultModel;
  final String? defaultEffort;
  final double? defaultTemperature;
  final double? maxCostUsd;
  final String costWindow;
  final String networkMode;
  final List<String> networkAllowlist;
  final bool dispatchHeld;
  final bool autoCommit;
  final List<HubWorkspaceCatalogItem> mcpServers;
  final List<HubWorkspaceCatalogItem> connectors;
  final List<Map<String, dynamic>> connectorPacks;
  final List<HubWorkspaceCatalogItem> tools;
  final List<HubWorkspaceCatalogItem> subagents;
  final List<String> externalDirs;
  final List<HubWorkspaceDir> dirEntries;
  final List<Map<String, dynamic>> envVars;
  final List<String> warnings;
  final List<Map<String, dynamic>> rawMcpServers;
  final List<Map<String, dynamic>> rawConnectors;
  final List<Map<String, dynamic>> rawConnectorPacks;
  final List<Map<String, dynamic>> rawTools;
  final List<Map<String, dynamic>> rawSubagents;

  factory HubWorkspaceCatalog.fromJson(Map<String, dynamic> json) {
    List<Map<String, dynamic>> parseMaps(Object? raw) {
      if (raw is! List) return const [];
      return raw
          .whereType<Map>()
          .map((e) => Map<String, dynamic>.from(e))
          .toList(growable: false);
    }

    List<HubWorkspaceCatalogItem> parseItems(
      List<Map<String, dynamic>> maps,
      String nameKey,
    ) {
      return maps
          .map((map) {
            return HubWorkspaceCatalogItem(
              name:
                  map[nameKey]?.toString() ??
                  map['id']?.toString() ??
                  map['name']?.toString() ??
                  '',
              enabled: map['enabled'] == true,
              detail:
                  map['url']?.toString() ??
                  map['command']?.toString() ??
                  map['description']?.toString() ??
                  '',
              trustState: map['trust_state']?.toString(),
            );
          })
          .toList(growable: false);
    }

    final rawNet = json['network_policy'];
    final netMap = rawNet is Map ? Map<String, dynamic>.from(rawNet) : null;
    final rawAllowlist = netMap?['allowlist'];
    final rawDirs = json['external_dirs'] ?? json['dirs'];
    final dirList = rawDirs is List
        ? rawDirs
              .map(HubWorkspaceDir.fromJson)
              .where((d) => d.path.isNotEmpty)
              .toList(growable: false)
        : const <HubWorkspaceDir>[];
    final rawMcps = parseMaps(json['mcp_servers']);
    final rawConns = parseMaps(json['connectors']);
    final rawPacks = parseMaps(json['connector_packs']);
    final rawToolMaps = parseMaps(json['tools']);
    final rawSubMaps = parseMaps(json['subagents']);
    final rawWarnings = json['warnings'];

    return HubWorkspaceCatalog(
      workspace: json['workspace']?.toString() ?? '',
      defaultProvider: json['default_provider']?.toString(),
      defaultModel: json['default_model']?.toString(),
      defaultEffort: normalizeEffortWire(json['default_effort']?.toString()),
      defaultTemperature: (json['default_temperature'] as num?)?.toDouble(),
      maxCostUsd: (json['max_cost_usd'] as num?)?.toDouble(),
      costWindow: json['cost_window']?.toString() ?? 'lifetime',
      networkMode: netMap?['mode']?.toString() ?? 'deny',
      networkAllowlist: rawAllowlist is List
          ? rawAllowlist.map((e) => e.toString()).toList(growable: false)
          : const [],
      dispatchHeld: json['dispatch_held'] == true,
      autoCommit: json['auto_commit'] != false,
      mcpServers: parseItems(rawMcps, 'name'),
      connectors: parseItems(rawConns, 'title'),
      connectorPacks: rawPacks,
      tools: parseItems(rawToolMaps, 'id'),
      subagents: parseItems(rawSubMaps, 'id'),
      externalDirs: dirList.map((d) => d.path).toList(growable: false),
      dirEntries: dirList,
      envVars: parseMaps(json['env_vars']),
      warnings: rawWarnings is List
          ? rawWarnings.map((e) => e.toString()).toList(growable: false)
          : const [],
      rawMcpServers: rawMcps,
      rawConnectors: rawConns,
      rawConnectorPacks: rawPacks,
      rawTools: rawToolMaps,
      rawSubagents: rawSubMaps,
    );
  }
}

class HubAgent {
  const HubAgent({
    required this.id,
    required this.name,
    required this.workspace,
    required this.role,
    required this.state,
    this.workerType,
    this.lifecycle = 'ephemeral',
    this.idleTtlSecs,
    this.terminatedAtMs,
    this.instructions,
    this.provider,
    this.model,
    this.effort,
    this.temperature,
    this.toolProfile = 'full',
    this.approvalMode = 'ask',
    this.workspaceIsolation = 'shared_lock',
    this.notifyManager = 'always',
    this.maxCostUsd,
    this.costWindow = 'lifetime',
    this.runDeadlineSecs,
    this.maxConcurrency,
    this.managedBy,
    this.agentDefinition,
  });

  final String id;
  final String name;
  final String workspace;
  final String role;
  final String state;
  final String? workerType;
  final String lifecycle;
  final int? idleTtlSecs;
  final int? terminatedAtMs;
  final String? instructions;
  final String? provider;
  final String? model;
  final String? effort;
  final double? temperature;
  final String toolProfile;
  final String approvalMode;
  final String workspaceIsolation;
  final String notifyManager;
  final double? maxCostUsd;
  final String costWindow;
  final int? runDeadlineSecs;
  final int? maxConcurrency;
  final String? managedBy;
  final String? agentDefinition;

  bool get isOrchestrator => role == 'orchestrator';
  bool get isTerminated => state == 'terminated';
  bool get isPaused => state == 'paused';

  factory HubAgent.fromJson(Map<String, dynamic> json) {
    return HubAgent(
      id: json['id']?.toString() ?? '',
      name: json['name']?.toString() ?? '',
      workspace: json['workspace']?.toString() ?? '',
      role: json['role']?.toString() ?? 'worker',
      state: json['state']?.toString() ?? 'active',
      workerType: json['worker_type']?.toString(),
      lifecycle: json['lifecycle']?.toString() ?? 'ephemeral',
      idleTtlSecs: (json['idle_ttl_secs'] as num?)?.toInt(),
      terminatedAtMs: (json['terminated_at_ms'] as num?)?.toInt(),
      instructions: json['instructions']?.toString(),
      provider: json['provider']?.toString(),
      model: json['model']?.toString(),
      effort: normalizeEffortWire(json['effort']?.toString()),
      temperature: (json['temperature'] as num?)?.toDouble(),
      toolProfile: json['tool_profile']?.toString() ?? 'full',
      approvalMode: json['approval_mode']?.toString() ?? 'ask',
      workspaceIsolation:
          json['workspace_isolation']?.toString() ?? 'shared_lock',
      notifyManager: json['notify_manager']?.toString() ?? 'always',
      maxCostUsd: (json['max_cost_usd'] as num?)?.toDouble(),
      costWindow: json['cost_window']?.toString() ?? 'lifetime',
      runDeadlineSecs: (json['run_deadline_secs'] as num?)?.toInt(),
      maxConcurrency: (json['max_concurrency'] as num?)?.toInt(),
      managedBy: json['managed_by']?.toString(),
      agentDefinition: json['agent_definition']?.toString(),
    );
  }
}

class WorkerTypeSummary {
  const WorkerTypeSummary({
    required this.id,
    required this.title,
    required this.summary,
    required this.toolProfile,
    required this.approvalMode,
    this.workspaceIsolation = 'shared_lock',
    this.notifyManager = 'always',
    this.provider,
    this.model,
    this.effort,
    this.temperature,
    this.instructions = '',
    this.builtin = true,
    this.activeWorkers = 0,
    this.memoryCount = 0,
  });

  final String id;
  final String title;
  final String summary;
  final String toolProfile;
  final String approvalMode;
  final String workspaceIsolation;
  final String notifyManager;
  final String? provider;
  final String? model;
  final String? effort;
  final double? temperature;
  final String instructions;
  final bool builtin;
  final int activeWorkers;
  final int memoryCount;

  factory WorkerTypeSummary.fromJson(Map<String, dynamic> json) {
    return WorkerTypeSummary(
      id: json['id']?.toString() ?? '',
      title: json['title']?.toString() ?? '',
      summary: json['summary']?.toString() ?? '',
      toolProfile: json['tool_profile']?.toString() ?? 'full',
      approvalMode: json['approval_mode']?.toString() ?? 'ask',
      workspaceIsolation:
          json['workspace_isolation']?.toString() ?? 'shared_lock',
      notifyManager: json['notify_manager']?.toString() ?? 'always',
      provider: json['provider']?.toString(),
      model: json['model']?.toString(),
      effort: json['effort']?.toString(),
      temperature: (json['temperature'] as num?)?.toDouble(),
      instructions: json['instructions']?.toString() ?? '',
      builtin: json['builtin'] != false,
      activeWorkers: (json['active_workers'] as num?)?.toInt() ?? 0,
      memoryCount: (json['memory_count'] as num?)?.toInt() ?? 0,
    );
  }
}

class HubRun {
  const HubRun({
    required this.id,
    required this.agentId,
    required this.sessionId,
    required this.prompt,
    required this.state,
    this.origin = 'manual',
    this.triggerId,
    this.taskId,
    this.parentRunId,
    this.parkedReason,
    this.startedAtMs = 0,
    this.endedAtMs,
    this.lastEventAtMs,
    this.dismissedAtMs,
    this.estCostUsd,
    this.error,
  });

  final String id;
  final String agentId;
  final String sessionId;
  final String prompt;
  final String state;
  final String origin;
  final String? triggerId;
  final String? taskId;
  final String? parentRunId;
  final String? parkedReason;
  final int startedAtMs;
  final int? endedAtMs;
  final int? lastEventAtMs;
  final int? dismissedAtMs;
  final double? estCostUsd;
  final String? error;

  bool get isActive =>
      state == 'queued' || state == 'running' || state == 'parked';

  factory HubRun.fromJson(Map<String, dynamic> json) {
    return HubRun(
      id: json['id']?.toString() ?? '',
      agentId: json['agent_id']?.toString() ?? '',
      sessionId: json['session_id']?.toString() ?? '',
      prompt: json['prompt']?.toString() ?? '',
      state: json['state']?.toString() ?? 'queued',
      origin: json['origin']?.toString() ?? 'manual',
      triggerId: json['trigger_id']?.toString(),
      taskId: json['task_id']?.toString(),
      parentRunId: json['parent_run_id']?.toString(),
      parkedReason: json['parked_reason']?.toString(),
      startedAtMs: (json['started_at_ms'] as num?)?.toInt() ?? 0,
      endedAtMs: (json['ended_at_ms'] as num?)?.toInt(),
      lastEventAtMs: (json['last_event_at_ms'] as num?)?.toInt(),
      dismissedAtMs: (json['dismissed_at_ms'] as num?)?.toInt(),
      estCostUsd: (json['est_cost_usd'] as num?)?.toDouble(),
      error: json['error']?.toString(),
    );
  }
}

class HubThreadSummary {
  const HubThreadSummary({
    required this.sessionId,
    this.agentId = '',
    this.externalThreadKey,
    this.title,
    this.provider,
    this.model,
    this.approvalMode,
    this.effort,
    this.temperature,
    this.createdAtMs = 0,
    this.updatedAtMs = 0,
  });

  final String sessionId;
  final String agentId;
  final String? externalThreadKey;
  final String? title;
  final String? provider;
  final String? model;
  final String? approvalMode;
  final String? effort;
  final double? temperature;
  final int createdAtMs;
  final int updatedAtMs;

  bool get isInternalOps => externalThreadKey == 'hub-ops';

  factory HubThreadSummary.fromJson(Map<String, dynamic> json) {
    return HubThreadSummary(
      sessionId:
          json['session_id']?.toString() ?? json['sessionId']?.toString() ?? '',
      agentId:
          json['agent_id']?.toString() ?? json['agentId']?.toString() ?? '',
      externalThreadKey:
          json['external_thread_key']?.toString() ??
          json['externalThreadKey']?.toString(),
      title: json['title']?.toString(),
      provider: json['provider']?.toString(),
      model: json['model']?.toString(),
      approvalMode:
          json['approval_mode']?.toString() ?? json['approvalMode']?.toString(),
      effort: json['effort']?.toString(),
      temperature: (json['temperature'] as num?)?.toDouble(),
      createdAtMs:
          (json['created_at_ms'] as num?)?.toInt() ??
          (json['createdAtMs'] as num?)?.toInt() ??
          0,
      updatedAtMs:
          (json['updated_at_ms'] as num?)?.toInt() ??
          (json['updatedAtMs'] as num?)?.toInt() ??
          0,
    );
  }
}

class HubTranscriptEntry extends AgentTranscriptEntry {
  const HubTranscriptEntry({
    required super.type,
    required super.id,
    super.text = '',
    super.reasoning = '',
    super.name,
    super.args = '',
    super.status,
    super.output,
    super.editDiff = const [],
    super.turnId,
    this.source,
    super.atMs = 0,
    super.agent,
    super.report,
    super.childSessionId,
    super.model,
    super.stepsUsed,
    super.maxSteps,
    super.activeTool,
    super.questions = const [],
    super.answers = const [],
    super.resolved = false,
  });

  final String? source;

  factory HubTranscriptEntry.fromJson(Map<String, dynamic> json) {
    final base = AgentTranscriptEntry.fromJson(json);
    final rawData = json['data'];
    final data = rawData is Map ? Map<String, dynamic>.from(rawData) : json;
    return HubTranscriptEntry(
      type: base.type,
      id: base.id,
      text: base.text,
      reasoning: base.reasoning,
      name: base.name,
      args: base.args,
      status: base.status,
      output: base.output,
      editDiff: base.editDiff,
      turnId: base.turnId,
      source: data['source']?.toString(),
      atMs: base.atMs,
      agent: base.agent,
      report: base.report,
      childSessionId: base.childSessionId,
      model: base.model,
      stepsUsed: base.stepsUsed,
      maxSteps: base.maxSteps,
      activeTool: base.activeTool,
      questions: base.questions,
      answers: base.answers,
      resolved: base.resolved,
    );
  }
}

class HubSessionEvents {
  const HubSessionEvents({
    required this.sessionId,
    this.live = false,
    this.status = 'idle',
    this.provider,
    this.model,
    this.effort,
    this.temperature,
    this.approvalMode,
    this.entries = const [],
    this.streamingText = '',
    this.streamingReasoning = '',
    this.activeTool,
    this.totalEntries = 0,
    this.hasMore = false,
    this.nextBefore,
    this.loopState,
    this.usage = const {},
    this.context,
    this.metrics = const AgentTurnMetrics(),
  });

  final String sessionId;
  final bool live;
  final String status;
  final String? provider;
  final String? model;
  final String? effort;
  final double? temperature;
  final String? approvalMode;
  final List<HubTranscriptEntry> entries;
  final String streamingText;
  final String streamingReasoning;
  final String? activeTool;
  final int totalEntries;
  final bool hasMore;
  final int? nextBefore;
  final Map<String, dynamic>? loopState;
  final Map<String, dynamic> usage;
  final Map<String, dynamic>? context;
  final AgentTurnMetrics metrics;

  factory HubSessionEvents.fromJson(Map<String, dynamic> json) {
    final rawEntries = json['entries'];
    final rawStatus = json['status'];
    final statusStr = rawStatus is String
        ? rawStatus
        : (rawStatus is Map
              ? (rawStatus['type']?.toString() ??
                    rawStatus['state']?.toString() ??
                    'idle')
              : 'idle');
    final rawUsage = json['usage'];
    final rawContext = json['context'];
    final rawMetrics = json['metrics'];
    final rawLoop = json['loop_state'] ?? json['loopState'];
    return HubSessionEvents(
      sessionId:
          json['session_id']?.toString() ?? json['sessionId']?.toString() ?? '',
      live: json['live'] == true,
      status: statusStr,
      provider: json['provider']?.toString(),
      model: json['model']?.toString(),
      effort: normalizeEffortWire(json['effort']?.toString()),
      temperature: (json['temperature'] as num?)?.toDouble(),
      approvalMode:
          json['approval_mode']?.toString() ?? json['approvalMode']?.toString(),
      entries: rawEntries is List
          ? rawEntries
                .whereType<Map>()
                .map(
                  (e) =>
                      HubTranscriptEntry.fromJson(Map<String, dynamic>.from(e)),
                )
                .toList(growable: false)
          : const [],
      streamingText:
          json['streaming_text']?.toString() ??
          json['streamingText']?.toString() ??
          '',
      streamingReasoning:
          json['streaming_reasoning']?.toString() ??
          json['streamingReasoning']?.toString() ??
          '',
      activeTool:
          json['active_tool']?.toString() ?? json['activeTool']?.toString(),
      totalEntries: (json['total_entries'] as num?)?.toInt() ?? 0,
      hasMore: json['has_more'] == true,
      nextBefore: (json['next_before'] as num?)?.toInt(),
      loopState: rawLoop is Map ? Map<String, dynamic>.from(rawLoop) : null,
      usage: rawUsage is Map ? Map<String, dynamic>.from(rawUsage) : const {},
      context: rawContext is Map ? Map<String, dynamic>.from(rawContext) : null,
      metrics: rawMetrics is Map
          ? AgentTurnMetrics.fromJson(Map<String, dynamic>.from(rawMetrics))
          : const AgentTurnMetrics(),
    );
  }
}

class HubQuestionOption {
  const HubQuestionOption({required this.label, this.description});

  final String label;
  final String? description;

  factory HubQuestionOption.fromJson(Map<String, dynamic> json) {
    return HubQuestionOption(
      label: json['label']?.toString() ?? '',
      description: json['description']?.toString(),
    );
  }
}

class HubQuestionPrompt {
  const HubQuestionPrompt({
    required this.header,
    required this.question,
    this.options = const [],
    this.multiple = false,
  });

  final String header;
  final String question;
  final List<HubQuestionOption> options;
  final bool multiple;

  factory HubQuestionPrompt.fromJson(Map<String, dynamic> json) {
    final rawOptions = json['options'];
    return HubQuestionPrompt(
      header: json['header']?.toString() ?? '',
      question: json['question']?.toString() ?? '',
      options: rawOptions is List
          ? rawOptions
                .whereType<Map>()
                .map(
                  (e) =>
                      HubQuestionOption.fromJson(Map<String, dynamic>.from(e)),
                )
                .toList(growable: false)
          : const [],
      multiple: json['multiple'] == true || json['multiSelect'] == true,
    );
  }
}

class HubInboxItem {
  const HubInboxItem({
    required this.kind,
    required this.sessionId,
    required this.requestId,
    required this.agentId,
    required this.agentName,
    required this.workspace,
    required this.title,
    this.runId,
    this.detail = '',
    this.interrupted = false,
    this.stale = false,
    this.createdAtMs = 0,
    this.approvalKind,
    this.questions = const [],
    this.raw = const {},
  });

  final String kind;
  final String sessionId;
  final String requestId;
  final String agentId;
  final String agentName;
  final String workspace;
  final String title;
  final String? runId;
  final String detail;
  final bool interrupted;
  final bool stale;
  final int createdAtMs;
  final String? approvalKind;
  final List<HubQuestionPrompt> questions;
  final Map<String, dynamic> raw;

  bool get isQuestion => kind == 'question';

  factory HubInboxItem.fromJson(Map<String, dynamic> json) {
    final preview = json['preview'];
    final previewTitle = preview is Map ? preview['title']?.toString() : null;
    final previewDetail = preview is Map ? preview['detail']?.toString() : null;
    final rawQuestions = json['questions'];
    return HubInboxItem(
      kind: json['kind']?.toString() ?? 'approval',
      sessionId: json['session_id']?.toString() ?? '',
      requestId: json['request_id']?.toString() ?? '',
      agentId: json['agent_id']?.toString() ?? '',
      agentName: json['agent_name']?.toString() ?? '',
      workspace: json['workspace']?.toString() ?? '',
      runId: json['run_id']?.toString(),
      title: previewTitle ?? json['title']?.toString() ?? 'Action required',
      detail: previewDetail ?? json['detail']?.toString() ?? '',
      interrupted: json['interrupted'] == true,
      stale: json['stale'] == true,
      createdAtMs: (json['created_at_ms'] as num?)?.toInt() ?? 0,
      approvalKind: json['approval_kind']?.toString(),
      questions: rawQuestions is List
          ? rawQuestions
                .whereType<Map>()
                .map(
                  (e) =>
                      HubQuestionPrompt.fromJson(Map<String, dynamic>.from(e)),
                )
                .toList(growable: false)
          : const [],
      raw: json,
    );
  }
}

class HubPermissionRequest {
  const HubPermissionRequest({
    required this.id,
    required this.workspace,
    required this.workerId,
    required this.workerName,
    required this.kind,
    required this.target,
    required this.requestedLevel,
    required this.reason,
    required this.status,
    this.sessionId,
  });

  final String id;
  final String workspace;
  final String workerId;
  final String workerName;
  final String? sessionId;
  final String kind;
  final String target;
  final String requestedLevel;
  final String reason;
  final String status;

  bool get isPending =>
      status == 'pending_orchestrator' || status == 'escalated';

  factory HubPermissionRequest.fromJson(Map<String, dynamic> json) {
    return HubPermissionRequest(
      id: json['id']?.toString() ?? '',
      workspace: json['workspace']?.toString() ?? '',
      workerId: json['worker_id']?.toString() ?? '',
      workerName: json['worker_name']?.toString() ?? '',
      sessionId: json['session_id']?.toString(),
      kind: json['kind']?.toString() ?? 'tool',
      target: json['target']?.toString() ?? '',
      requestedLevel: json['requested_level']?.toString() ?? 'allow',
      reason: json['reason']?.toString() ?? '',
      status: json['status']?.toString() ?? 'pending_orchestrator',
    );
  }
}

class HubEnvRequest {
  const HubEnvRequest({
    required this.id,
    required this.workspace,
    required this.workerId,
    required this.workerName,
    required this.key,
    required this.description,
    required this.isSecret,
    required this.kind,
    required this.reason,
    required this.status,
    this.sessionId,
    this.targetAgentId,
    this.decisionNote,
    this.decidedBy,
    this.createdAtMs = 0,
    this.updatedAtMs = 0,
  });

  final String id;
  final String workspace;
  final String workerId;
  final String workerName;
  final String? sessionId;
  final String key;
  final String description;
  final bool isSecret;
  final String kind;
  final String reason;
  final String status;
  final String? targetAgentId;
  final String? decisionNote;
  final String? decidedBy;
  final int createdAtMs;
  final int updatedAtMs;

  bool get isPending =>
      status == 'pending_orchestrator' ||
      status == 'pending_user' ||
      status == 'escalated';

  factory HubEnvRequest.fromJson(Map<String, dynamic> json) {
    return HubEnvRequest(
      id: json['id']?.toString() ?? '',
      workspace: json['workspace']?.toString() ?? '',
      workerId: json['worker_id']?.toString() ?? '',
      workerName: json['worker_name']?.toString() ?? '',
      sessionId: json['session_id']?.toString(),
      key: json['key']?.toString() ?? '',
      description: json['description']?.toString() ?? '',
      isSecret: json['is_secret'] != false,
      kind: json['kind']?.toString() ?? 'provide_value',
      reason: json['reason']?.toString() ?? '',
      status: json['status']?.toString() ?? 'pending_user',
      targetAgentId: json['target_agent_id']?.toString(),
      decisionNote: json['decision_note']?.toString(),
      decidedBy: json['decided_by']?.toString(),
      createdAtMs: (json['created_at_ms'] as num?)?.toInt() ?? 0,
      updatedAtMs: (json['updated_at_ms'] as num?)?.toInt() ?? 0,
    );
  }
}

class HubSummarizeDeleteResult {
  const HubSummarizeDeleteResult({
    required this.deleted,
    required this.summary,
    this.usedModel = false,
    this.memory,
  });

  final bool deleted;
  final String summary;
  final bool usedModel;
  final HubMemory? memory;

  factory HubSummarizeDeleteResult.fromJson(Map<String, dynamic> json) {
    final rawMemory = json['memory'];
    return HubSummarizeDeleteResult(
      deleted: json['deleted'] != false,
      summary: json['summary']?.toString() ?? '',
      usedModel: json['used_model'] == true,
      memory: rawMemory is Map
          ? HubMemory.fromJson(Map<String, dynamic>.from(rawMemory))
          : null,
    );
  }
}

class HubMemory {
  const HubMemory({
    required this.id,
    required this.projectRoot,
    required this.scope,
    required this.kind,
    required this.title,
    required this.body,
    this.pinned = false,
    this.updatedAtMs = 0,
  });

  final String id;
  final String projectRoot;
  final String scope;
  final String kind;
  final String title;
  final String body;
  final bool pinned;
  final int updatedAtMs;

  factory HubMemory.fromJson(Map<String, dynamic> json) {
    return HubMemory(
      id: json['id']?.toString() ?? '',
      projectRoot: json['project_root']?.toString() ?? '',
      scope: (json['scope']?.toString().isNotEmpty ?? false)
          ? json['scope'].toString()
          : 'workspace',
      kind: json['kind']?.toString() ?? 'fact',
      title: json['title']?.toString() ?? '',
      body: json['body']?.toString() ?? '',
      pinned: json['pinned'] == true,
      updatedAtMs: (json['updated_at_ms'] as num?)?.toInt() ?? 0,
    );
  }
}

class HubTrigger {
  const HubTrigger({
    required this.id,
    required this.agentId,
    required this.kind,
    required this.spec,
    required this.prompt,
    required this.enabled,
    this.workspace,
    this.targetWorkerType,
    this.timezone,
    this.nextFireMs,
    this.authMode = 'bearer',
    this.webhookToken,
    this.webhookUrl,
    this.createdAtMs = 0,
    this.updatedAtMs = 0,
  });

  final String id;
  final String agentId;
  final String kind;
  final String spec;
  final String prompt;
  final bool enabled;
  final String? workspace;
  final String? targetWorkerType;
  final String? timezone;
  final int? nextFireMs;
  final String authMode;
  final String? webhookToken;
  final String? webhookUrl;
  final int createdAtMs;
  final int updatedAtMs;

  factory HubTrigger.fromJson(Map<String, dynamic> json) {
    return HubTrigger(
      id: json['id']?.toString() ?? '',
      agentId: json['agent_id']?.toString() ?? '',
      kind: json['kind']?.toString() ?? 'schedule',
      spec: json['spec']?.toString() ?? '',
      prompt: json['prompt']?.toString() ?? '',
      enabled: json['enabled'] != false,
      workspace: json['workspace']?.toString(),
      targetWorkerType: json['target_worker_type']?.toString(),
      timezone: json['timezone']?.toString(),
      nextFireMs: (json['next_fire_ms'] as num?)?.toInt(),
      authMode: json['auth_mode']?.toString() ?? 'bearer',
      webhookToken: json['webhook_token']?.toString(),
      webhookUrl: json['webhook_url']?.toString(),
      createdAtMs: (json['created_at_ms'] as num?)?.toInt() ?? 0,
      updatedAtMs: (json['updated_at_ms'] as num?)?.toInt() ?? 0,
    );
  }
}

class HubCreateTriggerResult {
  const HubCreateTriggerResult({
    required this.trigger,
    this.webhookToken,
    this.webhookUrl,
  });

  final HubTrigger trigger;
  final String? webhookToken;
  final String? webhookUrl;

  factory HubCreateTriggerResult.fromJson(Map<String, dynamic> json) {
    final rawTrigger = json['trigger'];
    final triggerMap = rawTrigger is Map
        ? Map<String, dynamic>.from(rawTrigger)
        : json;
    return HubCreateTriggerResult(
      trigger: HubTrigger.fromJson(triggerMap),
      webhookToken: json['webhook_token']?.toString(),
      webhookUrl: json['webhook_url']?.toString(),
    );
  }
}

class HubWorkspaceLink {
  const HubWorkspaceLink({
    required this.fromWorkspace,
    required this.toWorkspace,
    this.enabled = true,
    this.createdAtMs = 0,
  });

  final String fromWorkspace;
  final String toWorkspace;
  final bool enabled;
  final int createdAtMs;

  factory HubWorkspaceLink.fromJson(Map<String, dynamic> json) {
    return HubWorkspaceLink(
      fromWorkspace: json['from_workspace']?.toString() ?? '',
      toWorkspace: json['to_workspace']?.toString() ?? '',
      enabled: json['enabled'] != false,
      createdAtMs: (json['created_at_ms'] as num?)?.toInt() ?? 0,
    );
  }
}

class HubAuditEntry {
  const HubAuditEntry({
    required this.id,
    required this.action,
    required this.outcome,
    this.workspace,
    this.actorKind = 'system',
    this.actorId,
    this.targetKind,
    this.targetId,
    this.detail,
    this.tsMs = 0,
  });

  final String id;
  final String action;
  final String outcome;
  final String? workspace;
  final String actorKind;
  final String? actorId;
  final String? targetKind;
  final String? targetId;
  final String? detail;
  final int tsMs;

  factory HubAuditEntry.fromJson(Map<String, dynamic> json) {
    return HubAuditEntry(
      id: json['id']?.toString() ?? '',
      action: json['action']?.toString() ?? '',
      outcome: json['outcome']?.toString() ?? '',
      workspace: json['workspace']?.toString(),
      actorKind: json['actor_kind']?.toString() ?? 'system',
      actorId: json['actor_id']?.toString(),
      targetKind: json['target_kind']?.toString(),
      targetId: json['target_id']?.toString(),
      detail: json['detail']?.toString(),
      tsMs:
          (json['ts_ms'] as num?)?.toInt() ??
          (json['created_at_ms'] as num?)?.toInt() ??
          0,
    );
  }
}

class HubAgentActivity {
  const HubAgentActivity({
    required this.agentId,
    required this.workspace,
    this.agentName = '',
    this.runId,
    this.status = 'idle',
    this.activeTool,
    this.summary = '',
    this.updatedAtMs = 0,
  });

  final String agentId;
  final String workspace;
  final String agentName;
  final String? runId;
  final String status;
  final String? activeTool;
  final String summary;
  final int updatedAtMs;

  factory HubAgentActivity.fromJson(Map<String, dynamic> json) {
    return HubAgentActivity(
      agentId: json['agent_id']?.toString() ?? '',
      workspace: json['workspace']?.toString() ?? '',
      agentName: json['agent_name']?.toString() ?? '',
      runId: json['run_id']?.toString(),
      status: json['status']?.toString() ?? 'idle',
      activeTool: json['active_tool']?.toString(),
      summary: json['summary']?.toString() ?? '',
      updatedAtMs: (json['updated_at_ms'] as num?)?.toInt() ?? 0,
    );
  }
}

class HubBlueprintPreview {
  const HubBlueprintPreview({required this.yaml, this.existingSha256});

  final String yaml;
  final String? existingSha256;

  factory HubBlueprintPreview.fromJson(Map<String, dynamic> json) {
    return HubBlueprintPreview(
      yaml: json['yaml']?.toString() ?? '',
      existingSha256: json['existing_sha256']?.toString(),
    );
  }
}

class ProviderSummary {
  const ProviderSummary({
    required this.id,
    String? displayName,
    String? label,
    this.adapter = '',
    this.authKind = 'apiKey',
    required this.configured,
    this.statusBadge = '',
    this.envVars = const [],
    this.defaultModel,
    this.baseUrl,
    this.extension,
    this.isCustom = false,
  }) : displayName = displayName ?? label ?? id;

  final String id;
  final String displayName;
  final String adapter;
  final String authKind;
  final bool configured;
  final String statusBadge;
  final List<String> envVars;
  final String? defaultModel;
  final String? baseUrl;
  final ProviderExtension? extension;
  final bool isCustom;

  String get label => displayName;

  factory ProviderSummary.fromJson(Map<String, dynamic> json) {
    final id = json['id']?.toString() ?? '';
    final display =
        json['displayName']?.toString() ??
        json['display_name']?.toString() ??
        json['label']?.toString() ??
        id;
    final configured = json['configured'] == true || json['hasKey'] == true;
    final rawBadge =
        json['statusBadge']?.toString() ??
        json['status_badge']?.toString() ??
        '';
    final rawEnv = json['envVars'] ?? json['env_vars'];
    final rawExtension = json['extension'];
    final extension = rawExtension is Map
        ? ProviderExtension.fromJson(Map<String, dynamic>.from(rawExtension))
        : null;
    return ProviderSummary(
      id: id,
      displayName: display,
      adapter: json['adapter']?.toString() ?? '',
      authKind:
          json['authKind']?.toString() ??
          json['auth_kind']?.toString() ??
          'apiKey',
      configured: configured,
      statusBadge: rawBadge.isNotEmpty
          ? rawBadge
          : (configured ? 'configured' : 'unset'),
      envVars: rawEnv is List
          ? rawEnv.map((e) => e.toString()).toList(growable: false)
          : const [],
      defaultModel:
          json['defaultModel']?.toString() ?? json['default_model']?.toString(),
      baseUrl: json['baseUrl']?.toString() ?? json['base_url']?.toString(),
      extension: extension != null && !extension.isEmpty ? extension : null,
      isCustom: json['isCustom'] == true || json['is_custom'] == true,
    );
  }
}

class ModelItem {
  const ModelItem({
    required this.id,
    required this.provider,
    String? displayName,
    this.contextWindowTokens,
    this.maxOutputTokens,
    this.supportsReasoning = false,
    this.supportsVision = false,
    this.supportsTools = false,
    this.effortLevels = const [],
    this.loadState,
    this.isCustom = false,
  }) : displayName = displayName ?? id;

  final String id;
  final String provider;
  final String displayName;
  final int? contextWindowTokens;
  final int? maxOutputTokens;
  final bool supportsReasoning;
  final bool supportsVision;
  final bool supportsTools;
  final List<String> effortLevels;
  final String? loadState;
  final bool isCustom;

  factory ModelItem.fromJson(Map<String, dynamic> json) {
    final id = json['id']?.toString() ?? '';
    final rawLevels = json['effortLevels'] ?? json['effort_levels'];
    final effortLevels = rawLevels is List
        ? rawLevels.map((e) => e.toString()).toList(growable: false)
        : const <String>[];
    final loadState =
        json['loadState']?.toString() ?? json['load_state']?.toString();
    return ModelItem(
      id: id,
      provider: json['provider']?.toString() ?? '',
      displayName:
          json['displayName']?.toString() ??
          json['display_name']?.toString() ??
          id,
      contextWindowTokens:
          (json['contextWindowTokens'] as num?)?.toInt() ??
          (json['context_window_tokens'] as num?)?.toInt(),
      maxOutputTokens:
          (json['maxOutputTokens'] as num?)?.toInt() ??
          (json['max_output_tokens'] as num?)?.toInt(),
      supportsReasoning:
          json['supportsReasoning'] == true ||
          json['supports_reasoning'] == true,
      supportsVision:
          json['supportsVision'] == true || json['supports_vision'] == true,
      supportsTools:
          json['supportsTools'] == true || json['supports_tools'] == true,
      effortLevels: effortLevels,
      loadState: loadState,
      isCustom: json['isCustom'] == true || json['is_custom'] == true,
    );
  }
}

class ProbedModel {
  const ProbedModel({
    required this.id,
    this.loadState,
    this.contextWindow,
    this.nCtxTrain,
    this.effortLevels = const [],
    this.supportsVision,
    this.supportsTools,
    this.defaultTemperature,
    this.defaultTopP,
    this.defaultTopK,
  });

  final String id;
  final String? loadState;
  final int? contextWindow;
  final int? nCtxTrain;
  final List<String> effortLevels;
  final bool? supportsVision;
  final bool? supportsTools;
  final double? defaultTemperature;
  final double? defaultTopP;
  final int? defaultTopK;

  factory ProbedModel.fromJson(Map<String, dynamic> json) {
    final rawLevels = json['effortLevels'] ?? json['effort_levels'];
    return ProbedModel(
      id: json['id']?.toString() ?? '',
      loadState:
          json['loadState']?.toString() ?? json['load_state']?.toString(),
      contextWindow:
          (json['contextWindow'] as num?)?.toInt() ??
          (json['context_window'] as num?)?.toInt(),
      nCtxTrain:
          (json['nCtxTrain'] as num?)?.toInt() ??
          (json['n_ctx_train'] as num?)?.toInt(),
      effortLevels: rawLevels is List
          ? rawLevels.map((e) => e.toString()).toList(growable: false)
          : const [],
      supportsVision:
          (json['supportsVision'] ?? json['supports_vision']) is bool
          ? (json['supportsVision'] ?? json['supports_vision']) as bool
          : null,
      supportsTools: (json['supportsTools'] ?? json['supports_tools']) is bool
          ? (json['supportsTools'] ?? json['supports_tools']) as bool
          : null,
      defaultTemperature:
          ((json['defaultTemperature'] ?? json['default_temperature']) as num?)
              ?.toDouble(),
      defaultTopP: ((json['defaultTopP'] ?? json['default_top_p']) as num?)
          ?.toDouble(),
      defaultTopK: ((json['defaultTopK'] ?? json['default_top_k']) as num?)
          ?.toInt(),
    );
  }
}

class ProviderProbeResult {
  const ProviderProbeResult({
    required this.providerId,
    required this.reachable,
    this.models = const [],
    this.error,
    this.providers = const ProvidersCatalog(),
  });

  final String providerId;
  final bool reachable;
  final List<ProbedModel> models;
  final String? error;
  final ProvidersCatalog providers;

  factory ProviderProbeResult.fromJson(Map<String, dynamic> json) {
    final rawModels = json['models'];
    final rawProviders = json['providers'];
    return ProviderProbeResult(
      providerId:
          json['providerId']?.toString() ??
          json['provider_id']?.toString() ??
          '',
      reachable: json['reachable'] == true,
      models: rawModels is List
          ? rawModels
                .whereType<Map>()
                .map((e) => ProbedModel.fromJson(Map<String, dynamic>.from(e)))
                .toList(growable: false)
          : const [],
      error: json['error']?.toString(),
      providers: rawProviders is Map
          ? ProvidersCatalog.fromJson(Map<String, dynamic>.from(rawProviders))
          : const ProvidersCatalog(),
    );
  }
}

class LlamaServerStatus {
  const LlamaServerStatus({
    this.state = 'stopped',
    this.baseUrl = 'http://127.0.0.1:9931/v1/',
    this.configPath,
    this.configExists = false,
    this.binaryFound = false,
    this.pid,
    this.lastError,
    this.recentLogs = const [],
    this.cacheDir,
    this.cacheSource,
    this.cacheDirOverride,
  });

  final String state;
  final String baseUrl;
  final String? configPath;
  final bool configExists;
  final bool binaryFound;
  final int? pid;
  final String? lastError;
  final List<String> recentLogs;
  final String? cacheDir;
  final String? cacheSource;
  final String? cacheDirOverride;

  bool get isRunning =>
      state == 'running_managed' || state == 'running_external';
  bool get isManaged => state == 'running_managed';

  factory LlamaServerStatus.fromJson(Map<String, dynamic> json) {
    final rawLogs = json['recentLogs'] ?? json['recent_logs'];
    return LlamaServerStatus(
      state: json['state']?.toString() ?? 'stopped',
      baseUrl:
          json['baseUrl']?.toString() ??
          json['base_url']?.toString() ??
          'http://127.0.0.1:9931/v1/',
      configPath:
          json['configPath']?.toString() ?? json['config_path']?.toString(),
      configExists:
          json['configExists'] == true || json['config_exists'] == true,
      binaryFound: json['binaryFound'] == true || json['binary_found'] == true,
      pid: (json['pid'] as num?)?.toInt(),
      lastError:
          json['lastError']?.toString() ?? json['last_error']?.toString(),
      recentLogs: rawLogs is List
          ? rawLogs.map((e) => e.toString()).toList(growable: false)
          : const [],
      cacheDir: json['cacheDir']?.toString() ?? json['cache_dir']?.toString(),
      cacheSource:
          json['cacheSource']?.toString() ?? json['cache_source']?.toString(),
      cacheDirOverride:
          json['cacheDirOverride']?.toString() ??
          json['cache_dir_override']?.toString(),
    );
  }
}

class MlxServerOptions {
  const MlxServerOptions({
    this.ctxSize,
    this.maxTokens,
    this.temp,
    this.kvQuant,
    this.prefixCacheMem,
    this.prefixCacheDisk,
    this.noSplash = false,
  });

  final int? ctxSize;
  final int? maxTokens;
  final double? temp;
  final String? kvQuant;
  final String? prefixCacheMem;
  final String? prefixCacheDisk;
  final bool noSplash;

  Map<String, dynamic> toJson() => {
    if (ctxSize != null) 'ctxSize': ctxSize,
    if (maxTokens != null) 'maxTokens': maxTokens,
    if (temp != null) 'temp': temp,
    if (kvQuant != null && kvQuant!.trim().isNotEmpty)
      'kvQuant': kvQuant!.trim(),
    if (prefixCacheMem != null && prefixCacheMem!.trim().isNotEmpty)
      'prefixCacheMem': prefixCacheMem!.trim(),
    if (prefixCacheDisk != null && prefixCacheDisk!.trim().isNotEmpty)
      'prefixCacheDisk': prefixCacheDisk!.trim(),
    'noSplash': noSplash,
  };

  factory MlxServerOptions.fromJson(Map<String, dynamic> json) {
    return MlxServerOptions(
      ctxSize: ((json['ctxSize'] ?? json['ctx_size']) as num?)?.toInt(),
      maxTokens: ((json['maxTokens'] ?? json['max_tokens']) as num?)?.toInt(),
      temp: (json['temp'] as num?)?.toDouble(),
      kvQuant: (json['kvQuant'] ?? json['kv_quant'])?.toString(),
      prefixCacheMem: (json['prefixCacheMem'] ?? json['prefix_cache_mem'])
          ?.toString(),
      prefixCacheDisk: (json['prefixCacheDisk'] ?? json['prefix_cache_disk'])
          ?.toString(),
      noSplash: json['noSplash'] == true || json['no_splash'] == true,
    );
  }
}

class MlxServerStatus {
  const MlxServerStatus({
    this.state = 'stopped',
    this.baseUrl = 'http://127.0.0.1:11234/v1/',
    this.binaryFound = false,
    this.model,
    this.pid,
    this.lastError,
    this.recentLogs = const [],
    this.hfHome,
    this.options = const MlxServerOptions(),
  });

  final String state;
  final String baseUrl;
  final bool binaryFound;
  final String? model;
  final int? pid;
  final String? lastError;
  final List<String> recentLogs;
  final String? hfHome;
  final MlxServerOptions options;

  bool get isRunning =>
      state == 'running_managed' || state == 'running_external';
  bool get isManaged => state == 'running_managed';
  bool get isExternal => state == 'running_external';

  factory MlxServerStatus.fromJson(Map<String, dynamic> json) {
    final rawLogs = json['recentLogs'] ?? json['recent_logs'];
    final rawOptions = json['options'];
    return MlxServerStatus(
      state: json['state']?.toString() ?? 'stopped',
      baseUrl:
          json['baseUrl']?.toString() ??
          json['base_url']?.toString() ??
          'http://127.0.0.1:11234/v1/',
      binaryFound: json['binaryFound'] == true || json['binary_found'] == true,
      model: json['model']?.toString(),
      pid: (json['pid'] as num?)?.toInt(),
      lastError:
          json['lastError']?.toString() ?? json['last_error']?.toString(),
      recentLogs: rawLogs is List
          ? rawLogs.map((e) => e.toString()).toList(growable: false)
          : const [],
      hfHome: json['hfHome']?.toString() ?? json['hf_home']?.toString(),
      options: rawOptions is Map
          ? MlxServerOptions.fromJson(Map<String, dynamic>.from(rawOptions))
          : const MlxServerOptions(),
    );
  }
}

class GpuDeviceInfo {
  const GpuDeviceInfo({
    required this.name,
    this.vendor = 'unknown',
    this.vramBytes,
    this.unifiedMemory = false,
  });

  final String name;
  final String vendor;
  final int? vramBytes;
  final bool unifiedMemory;

  factory GpuDeviceInfo.fromJson(Map<String, dynamic> json) => GpuDeviceInfo(
    name: json['name']?.toString() ?? '',
    vendor: json['vendor']?.toString() ?? 'unknown',
    vramBytes: ((json['vramBytes'] ?? json['vram_bytes']) as num?)?.toInt(),
    unifiedMemory:
        json['unifiedMemory'] == true || json['unified_memory'] == true,
  );
}

class LocalRuntimeAvailability {
  const LocalRuntimeAvailability({
    this.binaryFound = false,
    this.running = false,
    this.baseUrl,
    this.installHint,
  });

  final bool binaryFound;
  final bool running;
  final String? baseUrl;
  final String? installHint;

  factory LocalRuntimeAvailability.fromJson(Map<String, dynamic> json) =>
      LocalRuntimeAvailability(
        binaryFound:
            json['binaryFound'] == true || json['binary_found'] == true,
        running: json['running'] == true,
        baseUrl: (json['baseUrl'] ?? json['base_url'])?.toString(),
        installHint: (json['installHint'] ?? json['install_hint'])?.toString(),
      );
}

class SystemHardwareProfile {
  const SystemHardwareProfile({
    this.os = '',
    this.arch = '',
    this.cpuBrand,
    this.cpuCores = 1,
    this.isAppleSilicon = false,
    this.totalRamBytes = 0,
    this.availableRamBytes,
    this.recommendedModelMemoryBytes = 0,
    this.gpus = const [],
    this.downloadRoot,
    this.freeDiskBytes,
    this.llamaCpp = const LocalRuntimeAvailability(),
    this.mlx = const LocalRuntimeAvailability(),
    this.ollama = const LocalRuntimeAvailability(),
    this.hfCli = const LocalRuntimeAvailability(),
    this.preferredBackend = 'llama_cpp',
    this.notes = const [],
  });

  final String os;
  final String arch;
  final String? cpuBrand;
  final int cpuCores;
  final bool isAppleSilicon;
  final int totalRamBytes;
  final int? availableRamBytes;
  final int recommendedModelMemoryBytes;
  final List<GpuDeviceInfo> gpus;
  final String? downloadRoot;
  final int? freeDiskBytes;
  final LocalRuntimeAvailability llamaCpp;
  final LocalRuntimeAvailability mlx;
  final LocalRuntimeAvailability ollama;
  final LocalRuntimeAvailability hfCli;
  final String preferredBackend;
  final List<String> notes;

  factory SystemHardwareProfile.fromJson(Map<String, dynamic> json) {
    LocalRuntimeAvailability parseRt(String camel, String snake) {
      final raw = json[camel] ?? json[snake];
      return raw is Map
          ? LocalRuntimeAvailability.fromJson(Map<String, dynamic>.from(raw))
          : const LocalRuntimeAvailability();
    }

    final rawGpus = json['gpus'];
    final rawNotes = json['notes'];
    return SystemHardwareProfile(
      os: json['os']?.toString() ?? '',
      arch: json['arch']?.toString() ?? '',
      cpuBrand: (json['cpuBrand'] ?? json['cpu_brand'])?.toString(),
      cpuCores: ((json['cpuCores'] ?? json['cpu_cores']) as num?)?.toInt() ?? 1,
      isAppleSilicon:
          json['isAppleSilicon'] == true || json['is_apple_silicon'] == true,
      totalRamBytes:
          ((json['totalRamBytes'] ?? json['total_ram_bytes']) as num?)
              ?.toInt() ??
          0,
      availableRamBytes:
          ((json['availableRamBytes'] ?? json['available_ram_bytes']) as num?)
              ?.toInt(),
      recommendedModelMemoryBytes:
          ((json['recommendedModelMemoryBytes'] ??
                      json['recommended_model_memory_bytes'])
                  as num?)
              ?.toInt() ??
          0,
      gpus: rawGpus is List
          ? rawGpus
                .whereType<Map>()
                .map(
                  (e) => GpuDeviceInfo.fromJson(Map<String, dynamic>.from(e)),
                )
                .toList(growable: false)
          : const [],
      downloadRoot: (json['downloadRoot'] ?? json['download_root'])?.toString(),
      freeDiskBytes:
          ((json['freeDiskBytes'] ?? json['free_disk_bytes']) as num?)?.toInt(),
      llamaCpp: parseRt('llamaCpp', 'llama_cpp'),
      mlx: parseRt('mlx', 'mlx'),
      ollama: parseRt('ollama', 'ollama'),
      hfCli: parseRt('hfCli', 'hf_cli'),
      preferredBackend:
          (json['preferredBackend'] ?? json['preferred_backend'])?.toString() ??
          'llama_cpp',
      notes: rawNotes is List
          ? rawNotes.map((e) => e.toString()).toList(growable: false)
          : const [],
    );
  }
}

class HfGgufVariant {
  const HfGgufVariant({
    required this.id,
    this.quant,
    this.files = const [],
    this.includePatterns = const [],
    this.totalBytes = 0,
    this.splitCount = 1,
    this.fit = 'unknown',
    this.recommended = false,
  });

  final String id;
  final String? quant;
  final List<String> files;
  final List<String> includePatterns;
  final int totalBytes;
  final int splitCount;
  final String fit;
  final bool recommended;

  factory HfGgufVariant.fromJson(Map<String, dynamic> json) {
    final rawFiles = json['files'];
    final rawInc = json['includePatterns'] ?? json['include_patterns'];
    return HfGgufVariant(
      id: json['id']?.toString() ?? '',
      quant: json['quant']?.toString(),
      files: rawFiles is List
          ? rawFiles.map((e) => e.toString()).toList(growable: false)
          : const [],
      includePatterns: rawInc is List
          ? rawInc.map((e) => e.toString()).toList(growable: false)
          : const [],
      totalBytes:
          ((json['totalBytes'] ?? json['total_bytes']) as num?)?.toInt() ?? 0,
      splitCount:
          ((json['splitCount'] ?? json['split_count']) as num?)?.toInt() ?? 1,
      fit: json['fit']?.toString() ?? 'unknown',
      recommended: json['recommended'] == true,
    );
  }
}

class HfMmprojFile {
  const HfMmprojFile({required this.path, this.sizeBytes = 0, this.precision});

  final String path;
  final int sizeBytes;
  final String? precision;

  factory HfMmprojFile.fromJson(Map<String, dynamic> json) => HfMmprojFile(
    path: json['path']?.toString() ?? '',
    sizeBytes:
        ((json['sizeBytes'] ?? json['size_bytes']) as num?)?.toInt() ?? 0,
    precision: json['precision']?.toString(),
  );
}

class HfRepoInspection {
  const HfRepoInspection({
    this.repoId = '',
    this.revision = 'main',
    this.format = 'unknown',
    this.gated = false,
    this.maxContextLength,
    this.ggufVariants = const [],
    this.mmprojFiles = const [],
    this.draftFiles = const [],
    this.mlxTotalBytes = 0,
    this.mlxFileCount = 0,
    this.mlxFit = 'unknown',
    this.recommendedBackend,
    this.recommendedCtxSizes = const [8192],
    this.recommendedQuant,
    this.warnings = const [],
  });

  final String repoId;
  final String revision;
  final String format;
  final bool gated;
  final int? maxContextLength;
  final List<HfGgufVariant> ggufVariants;
  final List<HfMmprojFile> mmprojFiles;
  final List<String> draftFiles;
  final int mlxTotalBytes;
  final int mlxFileCount;
  final String mlxFit;
  final String? recommendedBackend;
  final List<int> recommendedCtxSizes;
  final String? recommendedQuant;
  final List<String> warnings;

  factory HfRepoInspection.fromJson(Map<String, dynamic> json) {
    final rawVariants = json['ggufVariants'] ?? json['gguf_variants'];
    final rawMmproj = json['mmprojFiles'] ?? json['mmproj_files'];
    final rawDrafts = json['draftFiles'] ?? json['draft_files'];
    final rawCtxs =
        json['recommendedCtxSizes'] ?? json['recommended_ctx_sizes'];
    final rawWarnings = json['warnings'];
    return HfRepoInspection(
      repoId: (json['repoId'] ?? json['repo_id'])?.toString() ?? '',
      revision: json['revision']?.toString() ?? 'main',
      format: json['format']?.toString() ?? 'unknown',
      gated: json['gated'] == true,
      maxContextLength:
          ((json['maxContextLength'] ?? json['max_context_length']) as num?)
              ?.toInt(),
      ggufVariants: rawVariants is List
          ? rawVariants
                .whereType<Map>()
                .map(
                  (e) => HfGgufVariant.fromJson(Map<String, dynamic>.from(e)),
                )
                .toList(growable: false)
          : const [],
      mmprojFiles: rawMmproj is List
          ? rawMmproj
                .whereType<Map>()
                .map((e) => HfMmprojFile.fromJson(Map<String, dynamic>.from(e)))
                .toList(growable: false)
          : const [],
      draftFiles: rawDrafts is List
          ? rawDrafts.map((e) => e.toString()).toList(growable: false)
          : const [],
      mlxTotalBytes:
          ((json['mlxTotalBytes'] ?? json['mlx_total_bytes']) as num?)
              ?.toInt() ??
          0,
      mlxFileCount:
          ((json['mlxFileCount'] ?? json['mlx_file_count']) as num?)?.toInt() ??
          0,
      mlxFit: (json['mlxFit'] ?? json['mlx_fit'])?.toString() ?? 'unknown',
      recommendedBackend:
          (json['recommendedBackend'] ?? json['recommended_backend'])
              ?.toString(),
      recommendedCtxSizes: rawCtxs is List
          ? rawCtxs
                .whereType<num>()
                .map((e) => e.toInt())
                .toList(growable: false)
          : const [8192],
      recommendedQuant: (json['recommendedQuant'] ?? json['recommended_quant'])
          ?.toString(),
      warnings: rawWarnings is List
          ? rawWarnings.map((e) => e.toString()).toList(growable: false)
          : const [],
    );
  }
}

class MlxServerActionResult {
  const MlxServerActionResult({required this.status, this.providers});

  final MlxServerStatus status;
  final ProvidersCatalog? providers;

  factory MlxServerActionResult.fromJson(Map<String, dynamic> json) {
    final statusRaw = json['status'];
    final providersRaw = json['providers'];
    return MlxServerActionResult(
      status: statusRaw is Map
          ? MlxServerStatus.fromJson(Map<String, dynamic>.from(statusRaw))
          : const MlxServerStatus(),
      providers: providersRaw is Map
          ? ProvidersCatalog.fromJson(Map<String, dynamic>.from(providersRaw))
          : null,
    );
  }
}

class LlamaCacheCleanupResult {
  const LlamaCacheCleanupResult({
    this.path = '',
    this.removedEntries = 0,
    this.freedBytes = 0,
  });

  final String path;
  final int removedEntries;
  final int freedBytes;

  factory LlamaCacheCleanupResult.fromJson(Map<String, dynamic> json) {
    return LlamaCacheCleanupResult(
      path: json['path']?.toString() ?? '',
      removedEntries:
          ((json['removedEntries'] ?? json['removed_entries']) as num?)
              ?.toInt() ??
          0,
      freedBytes:
          ((json['freedBytes'] ?? json['freed_bytes']) as num?)?.toInt() ?? 0,
    );
  }
}

class LlamaServerPresetModel {
  const LlamaServerPresetModel({
    required this.id,
    this.model,
    this.modelDraft,
    this.shard,
    this.mmproj,
    this.hfRepo,
    this.hfFile,
    this.loadOnStartup,
    this.ctxSize,
    this.imageMaxTokens,
    this.temp,
    this.topP,
    this.topK,
    this.nGpuLayers,
    this.flashAttn,
    this.cacheTypeK,
    this.cacheTypeV,
  });

  final String id;
  final String? model;
  final String? modelDraft;
  final String? shard;
  final String? mmproj;
  final String? hfRepo;
  final String? hfFile;
  final bool? loadOnStartup;
  final int? ctxSize;
  final int? imageMaxTokens;
  final double? temp;
  final double? topP;
  final int? topK;
  final String? nGpuLayers;
  final String? flashAttn;
  final String? cacheTypeK;
  final String? cacheTypeV;

  factory LlamaServerPresetModel.fromJson(Map<String, dynamic> json) {
    final loadRaw = json['loadOnStartup'] ?? json['load_on_startup'];
    return LlamaServerPresetModel(
      id: json['id']?.toString() ?? '',
      model: json['model']?.toString(),
      modelDraft: (json['modelDraft'] ?? json['model_draft'])?.toString(),
      shard: json['shard']?.toString(),
      mmproj: json['mmproj']?.toString(),
      hfRepo: (json['hfRepo'] ?? json['hf_repo'])?.toString(),
      hfFile: (json['hfFile'] ?? json['hf_file'])?.toString(),
      loadOnStartup: loadRaw is bool ? loadRaw : null,
      ctxSize: ((json['ctxSize'] ?? json['ctx_size']) as num?)?.toInt(),
      imageMaxTokens:
          ((json['imageMaxTokens'] ?? json['image_max_tokens']) as num?)
              ?.toInt(),
      temp: (json['temp'] as num?)?.toDouble(),
      topP: ((json['topP'] ?? json['top_p']) as num?)?.toDouble(),
      topK: ((json['topK'] ?? json['top_k']) as num?)?.toInt(),
      nGpuLayers: (json['nGpuLayers'] ?? json['n_gpu_layers'])?.toString(),
      flashAttn: (json['flashAttn'] ?? json['flash_attn'])?.toString(),
      cacheTypeK: (json['cacheTypeK'] ?? json['cache_type_k'])?.toString(),
      cacheTypeV: (json['cacheTypeV'] ?? json['cache_type_v'])?.toString(),
    );
  }
}

class HfDownloadDetectedFiles {
  const HfDownloadDetectedFiles({
    this.presetId,
    this.model,
    this.shards = const [],
    this.draft,
    this.mmproj,
  });

  final String? presetId;
  final String? model;
  final List<String> shards;
  final String? draft;
  final String? mmproj;

  factory HfDownloadDetectedFiles.fromJson(Map<String, dynamic> json) {
    final rawShards = json['shards'];
    return HfDownloadDetectedFiles(
      presetId: (json['presetId'] ?? json['preset_id'])?.toString(),
      model: json['model']?.toString(),
      shards: rawShards is List
          ? rawShards.map((e) => e.toString()).toList(growable: false)
          : const [],
      draft: json['draft']?.toString(),
      mmproj: json['mmproj']?.toString(),
    );
  }
}

class HfDownloadProgress {
  const HfDownloadProgress({
    this.percent,
    this.transferred,
    this.total,
    this.speed,
    this.eta,
    this.currentFile,
    this.summaryLine,
  });

  final int? percent;
  final String? transferred;
  final String? total;
  final String? speed;
  final String? eta;
  final String? currentFile;
  final String? summaryLine;

  String get formattedDetail {
    final parts = <String>[];
    if (percent != null) parts.add('$percent%');
    if (transferred != null && total != null) {
      parts.add('$transferred / $total');
    } else if (transferred != null) {
      parts.add(transferred!);
    }
    if (speed != null) parts.add(speed!);
    if (eta != null) parts.add('ETA $eta');
    if (parts.isEmpty && summaryLine != null && summaryLine!.isNotEmpty) {
      return summaryLine!;
    }
    return parts.join(' · ');
  }

  factory HfDownloadProgress.fromJson(Map<String, dynamic> json) {
    return HfDownloadProgress(
      percent: (json['percent'] as num?)?.toInt(),
      transferred: json['transferred']?.toString(),
      total: json['total']?.toString(),
      speed: json['speed']?.toString(),
      eta: json['eta']?.toString(),
      currentFile: (json['currentFile'] ?? json['current_file'])?.toString(),
      summaryLine: (json['summaryLine'] ?? json['summary_line'])?.toString(),
    );
  }
}

class HfLocalModel {
  const HfLocalModel({
    this.id = '',
    this.repoId = '',
    this.quant,
    this.ollamaRef = '',
    this.source = 'local_dir',
    this.format = 'gguf',
    this.localDir = '',
    this.modelPath = '',
    this.shards = const [],
    this.draftPath,
    this.mmprojPath,
    this.sizeBytes = 0,
  });

  final String id;
  final String repoId;
  final String? quant;
  final String ollamaRef;
  final String source;
  final String format;
  final String localDir;
  final String modelPath;
  final List<String> shards;
  final String? draftPath;
  final String? mmprojPath;
  final int sizeBytes;

  bool get isLocalDir => source == 'local_dir';
  bool get isMlx => format == 'mlx';

  factory HfLocalModel.fromJson(Map<String, dynamic> json) {
    final rawShards = json['shards'];
    return HfLocalModel(
      id: json['id']?.toString() ?? '',
      repoId: (json['repoId'] ?? json['repo_id'])?.toString() ?? '',
      quant: json['quant']?.toString(),
      ollamaRef: (json['ollamaRef'] ?? json['ollama_ref'])?.toString() ?? '',
      source: json['source']?.toString() ?? 'local_dir',
      format: json['format']?.toString() ?? 'gguf',
      localDir: (json['localDir'] ?? json['local_dir'])?.toString() ?? '',
      modelPath: (json['modelPath'] ?? json['model_path'])?.toString() ?? '',
      shards: rawShards is List
          ? rawShards.map((e) => e.toString()).toList(growable: false)
          : const [],
      draftPath: (json['draftPath'] ?? json['draft_path'])?.toString(),
      mmprojPath: (json['mmprojPath'] ?? json['mmproj_path'])?.toString(),
      sizeBytes:
          ((json['sizeBytes'] ?? json['size_bytes']) as num?)?.toInt() ?? 0,
    );
  }
}

class HfLibrarySnapshot {
  const HfLibrarySnapshot({
    this.downloadRoot,
    this.downloadRootSource,
    this.downloadDirOverride,
    this.models = const [],
  });

  final String? downloadRoot;
  final String? downloadRootSource;
  final String? downloadDirOverride;
  final List<HfLocalModel> models;

  factory HfLibrarySnapshot.fromJson(Map<String, dynamic> json) {
    final rawModels = json['models'];
    return HfLibrarySnapshot(
      downloadRoot: (json['downloadRoot'] ?? json['download_root'])?.toString(),
      downloadRootSource:
          (json['downloadRootSource'] ?? json['download_root_source'])
              ?.toString(),
      downloadDirOverride:
          (json['downloadDirOverride'] ?? json['download_dir_override'])
              ?.toString(),
      models: rawModels is List
          ? rawModels
                .whereType<Map>()
                .map((e) => HfLocalModel.fromJson(Map<String, dynamic>.from(e)))
                .toList(growable: false)
          : const [],
    );
  }
}

class HfDownloadStatus {
  const HfDownloadStatus({
    this.state = 'idle',
    this.binaryFound = false,
    this.binaryName,
    this.repoId,
    this.include = const [],
    this.downloadRoot,
    this.downloadRootSource,
    this.localDir,
    this.pid,
    this.lastError,
    this.recentLogs = const [],
    this.detected,
    this.registeredPreset = false,
    this.progress,
    this.discoveredModels = const [],
  });

  final String state;
  final bool binaryFound;
  final String? binaryName;
  final String? repoId;
  final List<String> include;
  final String? downloadRoot;
  final String? downloadRootSource;
  final String? localDir;
  final int? pid;
  final String? lastError;
  final List<String> recentLogs;
  final HfDownloadDetectedFiles? detected;
  final bool registeredPreset;
  final HfDownloadProgress? progress;
  final List<HfLocalModel> discoveredModels;

  bool get isRunning => state == 'running';
  bool get isCompleted => state == 'completed';
  bool get isFailed => state == 'failed';

  factory HfDownloadStatus.fromJson(Map<String, dynamic> json) {
    final rawInclude = json['include'];
    final rawLogs = json['recentLogs'] ?? json['recent_logs'];
    final rawDetected = json['detected'];
    final rawProgress = json['progress'];
    final rawDiscovered = json['discoveredModels'] ?? json['discovered_models'];
    return HfDownloadStatus(
      state: json['state']?.toString() ?? 'idle',
      binaryFound: (json['binaryFound'] ?? json['binary_found']) == true,
      binaryName: (json['binaryName'] ?? json['binary_name'])?.toString(),
      repoId: (json['repoId'] ?? json['repo_id'])?.toString(),
      include: rawInclude is List
          ? rawInclude.map((e) => e.toString()).toList(growable: false)
          : const [],
      downloadRoot: (json['downloadRoot'] ?? json['download_root'])?.toString(),
      downloadRootSource:
          (json['downloadRootSource'] ?? json['download_root_source'])
              ?.toString(),
      localDir: (json['localDir'] ?? json['local_dir'])?.toString(),
      pid: (json['pid'] as num?)?.toInt(),
      lastError: (json['lastError'] ?? json['last_error'])?.toString(),
      recentLogs: rawLogs is List
          ? rawLogs.map((e) => e.toString()).toList(growable: false)
          : const [],
      detected: rawDetected is Map
          ? HfDownloadDetectedFiles.fromJson(
              Map<String, dynamic>.from(rawDetected),
            )
          : null,
      registeredPreset:
          (json['registeredPreset'] ?? json['registered_preset']) == true,
      progress: rawProgress is Map
          ? HfDownloadProgress.fromJson(Map<String, dynamic>.from(rawProgress))
          : null,
      discoveredModels: rawDiscovered is List
          ? rawDiscovered
                .whereType<Map>()
                .map((e) => HfLocalModel.fromJson(Map<String, dynamic>.from(e)))
                .toList(growable: false)
          : const [],
    );
  }
}

class LlamaServerConfig {
  const LlamaServerConfig({
    this.path = '',
    this.exists = false,
    this.content = '',
    this.models = const [],
  });

  final String path;
  final bool exists;
  final String content;
  final List<LlamaServerPresetModel> models;

  factory LlamaServerConfig.fromJson(Map<String, dynamic> json) {
    final rawModels = json['models'];
    return LlamaServerConfig(
      path: json['path']?.toString() ?? '',
      exists: json['exists'] == true,
      content: json['content']?.toString() ?? '',
      models: rawModels is List
          ? rawModels
                .whereType<Map>()
                .map(
                  (e) => LlamaServerPresetModel.fromJson(
                    Map<String, dynamic>.from(e),
                  ),
                )
                .toList(growable: false)
          : const [],
    );
  }
}

class LlamaServerActionResult {
  const LlamaServerActionResult({required this.status, this.providers});

  final LlamaServerStatus status;
  final ProvidersCatalog? providers;

  factory LlamaServerActionResult.fromJson(Map<String, dynamic> json) {
    final rawStatus = json['status'];
    final rawProviders = json['providers'];
    return LlamaServerActionResult(
      status: rawStatus is Map
          ? LlamaServerStatus.fromJson(Map<String, dynamic>.from(rawStatus))
          : const LlamaServerStatus(),
      providers: rawProviders is Map
          ? ProvidersCatalog.fromJson(Map<String, dynamic>.from(rawProviders))
          : null,
    );
  }
}

class ProvidersCatalog {
  const ProvidersCatalog({
    this.defaultProvider,
    this.defaultModel,
    this.defaultEffort,
    this.defaultTemperature,
    this.providers = const [],
    this.models = const [],
    this.recentModels = const {},
  });

  final String? defaultProvider;
  final String? defaultModel;
  final String? defaultEffort;
  final double? defaultTemperature;
  final List<ProviderSummary> providers;
  final List<ModelItem> models;
  final Map<String, List<String>> recentModels;

  factory ProvidersCatalog.fromJson(Map<String, dynamic> json) {
    final rawProviders = json['providers'];
    final rawModels = json['models'];
    final rawRecent = json['recentModels'] ?? json['recent_models'];
    final recent = <String, List<String>>{};
    if (rawRecent is Map) {
      for (final entry in rawRecent.entries) {
        if (entry.value is List) {
          recent[entry.key.toString()] = (entry.value as List)
              .map((e) => e.toString())
              .toList(growable: false);
        }
      }
    }
    return ProvidersCatalog(
      defaultProvider:
          json['defaultProvider']?.toString() ??
          json['default_provider']?.toString(),
      defaultModel:
          json['defaultModel']?.toString() ?? json['default_model']?.toString(),
      defaultEffort:
          json['defaultEffort']?.toString() ??
          json['default_effort']?.toString(),
      defaultTemperature:
          (json['defaultTemperature'] as num?)?.toDouble() ??
          (json['default_temperature'] as num?)?.toDouble(),
      providers: rawProviders is List
          ? rawProviders
                .whereType<Map>()
                .map(
                  (e) => ProviderSummary.fromJson(Map<String, dynamic>.from(e)),
                )
                .toList(growable: false)
          : const [],
      models: rawModels is List
          ? rawModels
                .whereType<Map>()
                .map((e) => ModelItem.fromJson(Map<String, dynamic>.from(e)))
                .toList(growable: false)
          : const [],
      recentModels: recent,
    );
  }
}

class ChatGptLoginAttempt {
  const ChatGptLoginAttempt({
    required this.attemptId,
    required this.providerId,
    required this.url,
  });

  final String attemptId;
  final String providerId;
  final String url;

  factory ChatGptLoginAttempt.fromJson(Map<String, dynamic> json) {
    return ChatGptLoginAttempt(
      attemptId:
          json['attemptId']?.toString() ?? json['attempt_id']?.toString() ?? '',
      providerId:
          json['providerId']?.toString() ??
          json['provider_id']?.toString() ??
          '',
      url: json['url']?.toString() ?? '',
    );
  }
}

class CopyProvidersResult {
  const CopyProvidersResult({this.copied = 0, this.skipped = 0});

  final int copied;
  final int skipped;

  factory CopyProvidersResult.fromJson(Map<String, dynamic> json) {
    return CopyProvidersResult(
      copied: (json['copied'] as num?)?.toInt() ?? 0,
      skipped: (json['skipped'] as num?)?.toInt() ?? 0,
    );
  }
}

class HubTask {
  const HubTask({
    required this.id,
    required this.workspace,
    required this.title,
    this.orchestratorId = '',
    this.goal = '',
    this.status = 'open',
    this.assignedAgentId,
    this.activeRunId,
    this.summary,
    this.createdAtMs = 0,
    this.updatedAtMs = 0,
  });

  final String id;
  final String workspace;
  final String orchestratorId;
  final String title;
  final String goal;
  final String status;
  final String? assignedAgentId;
  final String? activeRunId;
  final String? summary;
  final int createdAtMs;
  final int updatedAtMs;

  factory HubTask.fromJson(Map<String, dynamic> json) {
    return HubTask(
      id: json['id']?.toString() ?? '',
      workspace: json['workspace']?.toString() ?? '',
      orchestratorId: json['orchestrator_id']?.toString() ?? '',
      title: json['title']?.toString() ?? '',
      goal: json['goal']?.toString() ?? '',
      status: json['status']?.toString() ?? 'open',
      assignedAgentId: json['assigned_agent_id']?.toString(),
      activeRunId: json['active_run_id']?.toString(),
      summary: json['summary']?.toString(),
      createdAtMs: (json['created_at_ms'] as num?)?.toInt() ?? 0,
      updatedAtMs: (json['updated_at_ms'] as num?)?.toInt() ?? 0,
    );
  }
}

class HubNotification {
  const HubNotification({
    required this.id,
    required this.workspace,
    required this.agentId,
    required this.agentName,
    required this.runId,
    required this.state,
    this.estCostUsd,
    required this.summary,
    this.createdAtMs = 0,
    this.acknowledged = false,
  });

  final String id;
  final String workspace;
  final String agentId;
  final String agentName;
  final String runId;
  final String state;
  final double? estCostUsd;
  final String summary;
  final int createdAtMs;
  final bool acknowledged;

  factory HubNotification.fromJson(Map<String, dynamic> json) {
    return HubNotification(
      id: json['id']?.toString() ?? '',
      workspace: json['workspace']?.toString() ?? '',
      agentId: json['agent_id']?.toString() ?? '',
      agentName: json['agent_name']?.toString() ?? '',
      runId: json['run_id']?.toString() ?? '',
      state: json['state']?.toString() ?? 'done',
      estCostUsd: (json['est_cost_usd'] as num?)?.toDouble(),
      summary: json['summary']?.toString() ?? '',
      createdAtMs: (json['created_at_ms'] as num?)?.toInt() ?? 0,
      acknowledged: json['acknowledged'] == true,
    );
  }
}

class WorkspaceEnvEntry {
  const WorkspaceEnvEntry({
    required this.key,
    this.description = '',
    this.isSecret = true,
    this.isSet = false,
    this.updatedAtMs = 0,
  });

  final String key;
  final String description;
  final bool isSecret;
  final bool isSet;
  final int updatedAtMs;

  factory WorkspaceEnvEntry.fromJson(Map<String, dynamic> json) {
    return WorkspaceEnvEntry(
      key: json['key']?.toString() ?? '',
      description: json['description']?.toString() ?? '',
      isSecret: json['is_secret'] != false,
      isSet: json['is_set'] == true,
      updatedAtMs: (json['updated_at_ms'] as num?)?.toInt() ?? 0,
    );
  }
}

class WorkspaceSearchMatch {
  const WorkspaceSearchMatch({
    required this.path,
    this.line,
    this.column,
    this.snippet = '',
  });

  final String path;
  final int? line;
  final int? column;
  final String snippet;

  factory WorkspaceSearchMatch.fromJson(Map<String, dynamic> json) {
    return WorkspaceSearchMatch(
      path: json['path']?.toString() ?? '',
      line: (json['line'] as num?)?.toInt(),
      column: (json['column'] as num?)?.toInt(),
      snippet: json['snippet']?.toString() ?? '',
    );
  }
}
