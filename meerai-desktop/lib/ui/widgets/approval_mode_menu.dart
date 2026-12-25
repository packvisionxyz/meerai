import 'package:material_ui/material_ui.dart';

import 'composer.dart';

class ApprovalModeMenu extends StatelessWidget {
  const ApprovalModeMenu({
    super.key,
    this.menuKey,
    required this.currentMode,
    this.enabled = true,
    required this.onSelected,
    this.tooltip,
    this.autoDescription = 'Run safe tools without asking each time.',
    this.askDescription = 'Ask before each write, command, or external tool.',
    this.planDescription = 'Propose steps before modifying files.',
  });

  final Key? menuKey;
  final String currentMode;
  final bool enabled;
  final ValueChanged<String> onSelected;
  final String? tooltip;
  final String autoDescription;
  final String askDescription;
  final String planDescription;

  String get _label => switch (currentMode) {
    'auto' => 'Auto',
    'plan' => 'Plan',
    _ => 'Ask',
  };

  IconData get _icon => switch (currentMode) {
    'auto' => Icons.bolt_outlined,
    'plan' => Icons.visibility_outlined,
    _ => Icons.shield_outlined,
  };

  String get _nextMode => switch (currentMode) {
    'ask' => 'auto',
    'auto' => 'plan',
    'plan' => 'ask',
    _ => 'auto',
  };

  String get _nextLabel => switch (_nextMode) {
    'auto' => 'Auto',
    'plan' => 'Plan',
    _ => 'Ask',
  };

  String get _resolvedTooltip =>
      tooltip ??
      switch (currentMode) {
        'auto' => 'Auto mode: $autoDescription',
        'plan' => 'Plan mode: $planDescription',
        _ => 'Ask mode: $askDescription',
      };

  @override
  Widget build(BuildContext context) {
    return ComposerChip(
      key: menuKey,
      leading: Icon(_icon),
      label: _label,
      tooltip: '$_resolvedTooltip — Click to switch to $_nextLabel',
      tone: ComposerChipTone.muted,
      showChevron: false,
      onTap: enabled ? () => onSelected(_nextMode) : null,
    );
  }
}
