import 'package:material_ui/material_ui.dart';

import 'composer.dart';

const List<AutocompleteItem> approvalModeCompletions = [
  AutocompleteItem(
    title: 'ask',
    subtitle: 'Prompt before edits and tools',
    insertText: 'ask',
    icon: Icons.shield_outlined,
  ),
  AutocompleteItem(
    title: 'auto',
    subtitle: 'Auto-approve scoped actions',
    insertText: 'auto',
    icon: Icons.bolt_outlined,
  ),
  AutocompleteItem(
    title: 'plan',
    subtitle: 'Read-only planning mode',
    insertText: 'plan',
    icon: Icons.menu_book_outlined,
  ),
];

const List<AutocompleteItem> reasoningEffortCompletions = [
  AutocompleteItem(title: 'low', insertText: 'low', icon: Icons.tune),
  AutocompleteItem(title: 'medium', insertText: 'medium', icon: Icons.tune),
  AutocompleteItem(title: 'high', insertText: 'high', icon: Icons.tune),
  AutocompleteItem(
    title: 'extrahigh',
    insertText: 'extrahigh',
    icon: Icons.tune,
  ),
  AutocompleteItem(title: 'max', insertText: 'max', icon: Icons.tune),
];

const List<AutocompleteItem> rewindScopeCompletions = [
  AutocompleteItem(
    title: 'both',
    subtitle: 'Undo code changes and conversation',
    insertText: 'both',
    icon: Icons.undo,
  ),
  AutocompleteItem(
    title: 'code',
    subtitle: 'Undo code changes only',
    insertText: 'code',
    icon: Icons.undo,
  ),
  AutocompleteItem(
    title: 'conversation',
    subtitle: 'Undo conversation only',
    insertText: 'conversation',
    icon: Icons.undo,
  ),
];

const Map<String, List<AutocompleteItem>> sharedSlashArgCompletions = {
  '/mode': approvalModeCompletions,
  '/effort': reasoningEffortCompletions,
  '/rewind': rewindScopeCompletions,
};

const Set<String> validApprovalModes = {'ask', 'auto', 'plan'};
const Set<String> validEffortLevels = {
  'low',
  'medium',
  'high',
  'extrahigh',
  'max',
};
const Set<String> validRewindScopes = {'both', 'code', 'conversation'};

String nextApprovalMode(String current) {
  return switch (current) {
    'ask' => 'auto',
    'auto' => 'plan',
    _ => 'ask',
  };
}
