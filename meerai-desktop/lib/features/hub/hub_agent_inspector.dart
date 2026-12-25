import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import 'hub_controller.dart';
import 'inspector/hub_inspector_behaviors_tab.dart';
import 'inspector/hub_inspector_memory_tab.dart';
import 'inspector/hub_inspector_sessions_tab.dart';

enum HubInspectorTab { sessions, behaviors, memory }

class HubAgentInspectorPanel extends StatefulWidget {
  const HubAgentInspectorPanel({
    super.key,
    required this.controller,
    required this.agent,
    required this.tab,
    required this.onTabChanged,
    required this.onClose,
    this.embedded = true,
  });

  final HubController controller;
  final HubAgent agent;
  final HubInspectorTab tab;
  final ValueChanged<HubInspectorTab> onTabChanged;
  final VoidCallback onClose;
  final bool embedded;

  @override
  State<HubAgentInspectorPanel> createState() => _HubAgentInspectorPanelState();
}

class _HubAgentInspectorPanelState extends State<HubAgentInspectorPanel> {
  String? _selectedMemoryScope;

  String get _defaultMemoryScope {
    if (widget.agent.isOrchestrator) return 'workspace';
    final wt = widget.agent.workerType?.trim();
    if (wt != null && wt.isNotEmpty) return 'worker_type:$wt';
    return 'workspace';
  }

  String get _effectiveMemoryScope =>
      _selectedMemoryScope ?? _defaultMemoryScope;

  @override
  void initState() {
    super.initState();
    _selectedMemoryScope = _defaultMemoryScope;
    if (widget.tab == HubInspectorTab.memory) {
      unawaited(widget.controller.loadMemories(scope: _effectiveMemoryScope));
    }
  }

  @override
  void didUpdateWidget(covariant HubAgentInspectorPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.agent.id != widget.agent.id ||
        oldWidget.agent.workerType != widget.agent.workerType) {
      _selectedMemoryScope = _defaultMemoryScope;
      if (widget.tab == HubInspectorTab.memory) {
        unawaited(widget.controller.loadMemories(scope: _effectiveMemoryScope));
      }
    } else if (oldWidget.tab != widget.tab &&
        widget.tab == HubInspectorTab.memory) {
      unawaited(widget.controller.loadMemories(scope: _effectiveMemoryScope));
    }
  }

  @override
  Widget build(BuildContext context) {
    final agent = widget.agent;
    return Container(
      key: const Key('hub-agent-inspector'),
      color: Colors.transparent,
      child: switch (widget.tab) {
        HubInspectorTab.sessions => HubInspectorSessionsTab(
          controller: widget.controller,
          agent: agent,
        ),
        HubInspectorTab.behaviors => HubInspectorBehaviorsTab(
          controller: widget.controller,
          agent: agent,
        ),
        HubInspectorTab.memory => HubInspectorMemoryTab(
          controller: widget.controller,
          agent: agent,
          defaultScope: _defaultMemoryScope,
          activeScope: _effectiveMemoryScope,
          onScopeChanged: (next) {
            setState(() => _selectedMemoryScope = next);
            unawaited(widget.controller.loadMemories(scope: next));
          },
        ),
      },
    );
  }
}
