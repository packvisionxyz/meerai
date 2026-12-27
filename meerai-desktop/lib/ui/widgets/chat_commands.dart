import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import 'composer.dart';
import 'form_dialog.dart';
import 'quick_pick_dialog.dart';
import 'tap_surface.dart';

class ChatSlashCommand {
  const ChatSlashCommand({
    required this.name,
    this.args = '',
    required this.description,
    this.takesArg = false,
    this.group = 'Commands',
  });

  final String name;
  final String args;
  final String description;
  final bool takesArg;
  final String group;

  String get insertText => takesArg ? '$name ' : name;

  String get displayLabel => args.isEmpty ? name : '$name $args';
}

class ChatSkillItem {
  const ChatSkillItem({
    required this.id,
    this.description = '',
    this.source = '',
    this.modelInvocable = true,
    this.relPath = '',
  });

  final String id;
  final String description;
  final String source;
  final bool modelInvocable;
  final String relPath;
}

enum ChatAutocompleteKind { none, slashCommand, slashArg, mention }

class ChatAutocompleteMatch {
  const ChatAutocompleteMatch({
    required this.kind,
    required this.replaceStart,
    required this.replaceEnd,
    required this.query,
    this.commandName,
  });

  final ChatAutocompleteKind kind;
  final int replaceStart;
  final int replaceEnd;
  final String query;
  final String? commandName;

  bool get isMention => kind == ChatAutocompleteKind.mention;

  Key get popupKey => isMention
      ? const Key('mention-autocomplete-popup')
      : const Key('slash-autocomplete-popup');
}

class ParsedSkillMentions {
  const ParsedSkillMentions({
    required this.skillIds,
    required this.cleanedPrompt,
    required this.displayText,
  });

  final List<String> skillIds;
  final String cleanedPrompt;
  final String displayText;
}

bool _isWhitespace(String ch) =>
    ch == ' ' || ch == '\t' || ch == '\n' || ch == '\r';

ChatAutocompleteMatch? detectChatAutocompleteTrigger(TextEditingValue value) {
  final text = value.text;
  if (text.isEmpty) return null;
  final rawCursor = value.selection.baseOffset;
  final cursor = rawCursor < 0 || rawCursor > text.length
      ? text.length
      : rawCursor;
  if (cursor == 0) return null;

  final prefix = text.substring(0, cursor);
  if (prefix.startsWith('/')) {
    var firstSpace = -1;
    for (var i = 0; i < prefix.length; i++) {
      if (_isWhitespace(prefix[i])) {
        firstSpace = i;
        break;
      }
    }
    if (firstSpace == -1) {
      return ChatAutocompleteMatch(
        kind: ChatAutocompleteKind.slashCommand,
        replaceStart: 0,
        replaceEnd: cursor,
        query: prefix,
      );
    }
    var argStart = firstSpace;
    while (argStart < prefix.length && _isWhitespace(prefix[argStart])) {
      argStart++;
    }
    final argPrefix = prefix.substring(argStart);
    if (!argPrefix.contains(' ') &&
        !argPrefix.contains('\t') &&
        !argPrefix.contains('\n') &&
        !argPrefix.contains('\r')) {
      return ChatAutocompleteMatch(
        kind: ChatAutocompleteKind.slashArg,
        replaceStart: argStart,
        replaceEnd: cursor,
        query: argPrefix,
        commandName: prefix.substring(0, firstSpace).toLowerCase(),
      );
    }
    return null;
  }

  var tokenStart = cursor;
  while (tokenStart > 0 && !_isWhitespace(text[tokenStart - 1])) {
    tokenStart--;
  }
  if (tokenStart < cursor && text[tokenStart] == '@') {
    return ChatAutocompleteMatch(
      kind: ChatAutocompleteKind.mention,
      replaceStart: tokenStart,
      replaceEnd: cursor,
      query: text.substring(tokenStart + 1, cursor),
    );
  }
  return null;
}

int _rankMatch(String candidate, String query) {
  final c = candidate.toLowerCase();
  final q = query.toLowerCase();
  if (q.isEmpty) return 0;
  if (c == q) return 0;
  if (c.startsWith(q)) return 1;
  final slashIdx = c.lastIndexOf('/');
  if (slashIdx != -1 && c.substring(slashIdx + 1).startsWith(q)) return 2;
  if (c.contains(q)) return 3;
  return 999;
}

List<AutocompleteItem> buildChatAutocompleteItems({
  required ChatAutocompleteMatch match,
  required List<ChatSlashCommand> commands,
  required List<ChatSkillItem> skills,
  required List<String> files,
  Map<String, List<AutocompleteItem>> argCompletions = const {},
  int maxItems = 12,
}) {
  final query = match.query.trim().toLowerCase();

  switch (match.kind) {
    case ChatAutocompleteKind.none:
      return const [];

    case ChatAutocompleteKind.slashCommand:
      final rankedCommands = <(int, int, AutocompleteItem)>[];
      for (var i = 0; i < commands.length; i++) {
        final cmd = commands[i];
        final nameRank = _rankMatch(cmd.name, query);
        final descRank =
            query.length >= 2 && cmd.description.toLowerCase().contains(query)
            ? 4
            : 999;
        final rank = nameRank < descRank ? nameRank : descRank;
        if (rank < 999) {
          rankedCommands.add((
            rank,
            i,
            AutocompleteItem(
              title: cmd.displayLabel,
              subtitle: cmd.description,
              insertText: cmd.insertText,
              icon: Icons.terminal,
              badge: cmd.group,
            ),
          ));
        }
      }
      rankedCommands.sort((a, b) {
        final cmp = a.$1.compareTo(b.$1);
        return cmp != 0 ? cmp : a.$2.compareTo(b.$2);
      });
      final out = rankedCommands.map((e) => e.$3).toList();

      final skillQuery = query.startsWith('/') ? query.substring(1) : query;
      if (skillQuery.length >= 2 && out.length < maxItems) {
        final skillMatches = skills.where((s) {
          return s.id.toLowerCase().contains(skillQuery) ||
              s.description.toLowerCase().contains(skillQuery);
        });
        for (final s in skillMatches) {
          if (out.length >= maxItems) break;
          out.add(
            AutocompleteItem(
              title: '/skill ${s.id}',
              subtitle: s.description,
              insertText: '/skill ${s.id} ',
              icon: Icons.auto_awesome_outlined,
              badge: 'skill',
            ),
          );
        }
      }
      return out.take(maxItems).toList(growable: false);

    case ChatAutocompleteKind.slashArg:
      final cmd = match.commandName;
      if (cmd == '/skill') {
        final ranked = <(int, int, ChatSkillItem)>[];
        for (var i = 0; i < skills.length; i++) {
          final s = skills[i];
          final idRank = _rankMatch(s.id, query);
          final descRank =
              query.isNotEmpty && s.description.toLowerCase().contains(query)
              ? 4
              : 999;
          final rank = idRank < descRank ? idRank : descRank;
          if (rank < 999) {
            ranked.add((rank, i, s));
          }
        }
        ranked.sort((a, b) {
          final cmp = a.$1.compareTo(b.$1);
          return cmp != 0 ? cmp : a.$2.compareTo(b.$2);
        });
        return ranked
            .take(maxItems)
            .map(
              (e) => AutocompleteItem(
                title: e.$3.id,
                subtitle: e.$3.description,
                insertText: '${e.$3.id} ',
                icon: Icons.auto_awesome_outlined,
                badge: e.$3.source.isEmpty ? 'skill' : e.$3.source,
              ),
            )
            .toList(growable: false);
      }
      final options = argCompletions[cmd];
      if (options == null || options.isEmpty) return const [];
      final ranked = <(int, int, AutocompleteItem)>[];
      for (var i = 0; i < options.length; i++) {
        final opt = options[i];
        final rank = _rankMatch(opt.title, query);
        if (rank < 999) {
          ranked.add((rank, i, opt));
        }
      }
      ranked.sort((a, b) {
        final cmp = a.$1.compareTo(b.$1);
        return cmp != 0 ? cmp : a.$2.compareTo(b.$2);
      });
      return ranked.take(maxItems).map((e) => e.$3).toList(growable: false);

    case ChatAutocompleteKind.mention:
      final skillOnlyPrefix = query.startsWith('skill');
      final skillQuery = query.startsWith('skill/')
          ? query.substring(6)
          : (query == 'skill' ? '' : query);
      final rankedSkills = <(int, int, ChatSkillItem)>[];
      for (var i = 0; i < skills.length; i++) {
        final s = skills[i];
        final idRank = _rankMatch(s.id, skillQuery);
        final prefRank = _rankMatch('skill/${s.id}', query);
        final descRank =
            query.isNotEmpty && s.description.toLowerCase().contains(query)
            ? 4
            : 999;
        var rank = idRank < prefRank ? idRank : prefRank;
        if (descRank < rank) rank = descRank;
        if (rank < 999) {
          rankedSkills.add((rank, i, s));
        }
      }
      rankedSkills.sort((a, b) {
        final cmp = a.$1.compareTo(b.$1);
        return cmp != 0 ? cmp : a.$2.compareTo(b.$2);
      });

      final rankedFiles = <(int, int, String)>[];
      for (var i = 0; i < files.length; i++) {
        final path = files[i];
        final rank = _rankMatch(path, query);
        if (rank < 999) {
          rankedFiles.add((rank, i, path));
        }
      }
      rankedFiles.sort((a, b) {
        final cmp = a.$1.compareTo(b.$1);
        return cmp != 0 ? cmp : a.$2.compareTo(b.$2);
      });

      final skillItems = rankedSkills
          .map(
            (e) => AutocompleteItem(
              title: '@skill/${e.$3.id}',
              subtitle: e.$3.description,
              insertText: '@skill/${e.$3.id} ',
              icon: Icons.auto_awesome_outlined,
              badge: e.$3.source.isEmpty ? 'skill' : e.$3.source,
            ),
          )
          .toList(growable: false);
      final fileItems = rankedFiles
          .map(
            (e) => AutocompleteItem(
              title: e.$3,
              insertText: '@${e.$3} ',
              icon: Icons.description_outlined,
              badge: 'file',
            ),
          )
          .toList(growable: false);

      if (skillOnlyPrefix) {
        final out = <AutocompleteItem>[...skillItems.take(maxItems)];
        if (out.length < maxItems) {
          out.addAll(fileItems.take(maxItems - out.length));
        }
        return out;
      }

      final out = <AutocompleteItem>[...skillItems.take(5)];
      final remaining = maxItems - out.length;
      if (remaining > 0) {
        out.addAll(fileItems.take(remaining));
      }
      if (out.length < maxItems && skillItems.length > 5) {
        out.addAll(skillItems.skip(5).take(maxItems - out.length));
      }
      return out;
  }
}

TextEditingValue applyChatAutocomplete(
  TextEditingValue current,
  ChatAutocompleteMatch match,
  AutocompleteItem item,
) {
  final text = current.text;
  final start = match.replaceStart.clamp(0, text.length);
  final end = match.replaceEnd.clamp(start, text.length);
  final updated = text.replaceRange(start, end, item.insertText);
  return TextEditingValue(
    text: updated,
    selection: TextSelection.collapsed(offset: start + item.insertText.length),
  );
}

class ChatAutocompleteState {
  const ChatAutocompleteState({
    this.items = const <AutocompleteItem>[],
    this.popupKey,
    this.match,
    this.isSlash = false,
  });

  final List<AutocompleteItem> items;
  final Key? popupKey;
  final ChatAutocompleteMatch? match;
  final bool isSlash;

  bool get isEmpty => items.isEmpty && popupKey == null && match == null;
}

class ChatAutocompleteController extends ValueNotifier<ChatAutocompleteState> {
  ChatAutocompleteController() : super(const ChatAutocompleteState());

  void clear() {
    if (!value.isEmpty) {
      value = const ChatAutocompleteState();
    }
  }

  void setCustom(ChatAutocompleteState next) {
    value = next;
  }

  void updateFromText(
    TextEditingValue textValue, {
    required List<ChatSlashCommand> commands,
    required List<ChatSkillItem> skills,
    required List<String> files,
    Map<String, List<AutocompleteItem>> argCompletions = const {},
  }) {
    final match = detectChatAutocompleteTrigger(textValue);
    if (match == null) {
      clear();
      return;
    }
    final items = buildChatAutocompleteItems(
      match: match,
      commands: commands,
      skills: skills,
      files: files,
      argCompletions: argCompletions,
    );
    if (items.isEmpty) {
      clear();
      return;
    }
    value = ChatAutocompleteState(
      items: items,
      popupKey: match.popupKey,
      match: match,
      isSlash: !match.isMention,
    );
  }

  void applySelection(
    TextEditingController composerController,
    AutocompleteItem item,
  ) {
    final match = value.match;
    if (match != null) {
      composerController.value = applyChatAutocomplete(
        composerController.value,
        match,
        item,
      );
    } else if (value.isSlash) {
      composerController.value = TextEditingValue(
        text: item.insertText,
        selection: TextSelection.collapsed(offset: item.insertText.length),
      );
    } else {
      final text = composerController.text;
      final atIdx = text.lastIndexOf('@');
      final next = atIdx == -1
          ? '@${item.insertText} '
          : '${text.substring(0, atIdx)}@${item.insertText} ';
      composerController.value = TextEditingValue(
        text: next,
        selection: TextSelection.collapsed(offset: next.length),
      );
    }
    clear();
  }

  ComposerAutocompleteConfig configFor(
    TextEditingController composerController,
  ) {
    return ComposerAutocompleteConfig(
      items: value.items,
      popupKey: value.popupKey,
      onSelect: (item) => applySelection(composerController, item),
      onDismiss: clear,
    );
  }
}

ParsedSkillMentions parseSkillMentions(
  String raw,
  Iterable<String> knownSkillIds,
) {
  final known = knownSkillIds.toSet();
  final trimmedRaw = raw.trim();
  if (known.isEmpty || !trimmedRaw.contains('@skill/')) {
    return ParsedSkillMentions(
      skillIds: const [],
      cleanedPrompt: trimmedRaw,
      displayText: trimmedRaw,
    );
  }

  final found = <String>[];
  final seen = <String>{};
  final cleanedLines = <String>[];

  for (final line in raw.split('\n')) {
    final keptTokens = <String>[];
    for (final token in line.split(RegExp(r'\s+'))) {
      if (token.isEmpty) continue;
      if (token.startsWith('@skill/')) {
        final id = token.substring(7);
        if (known.contains(id)) {
          if (seen.add(id)) {
            found.add(id);
          }
          continue;
        }
      }
      keptTokens.add(token);
    }
    if (keptTokens.isNotEmpty) {
      cleanedLines.add(keptTokens.join(' '));
    }
  }

  return ParsedSkillMentions(
    skillIds: found,
    cleanedPrompt: cleanedLines.join('\n').trim(),
    displayText: trimmedRaw,
  );
}

Future<void> showSkillsPickerDialog(
  BuildContext context, {
  required List<ChatSkillItem> skills,
  required ValueChanged<ChatSkillItem> onApplySkill,
  String title = 'Skills',
  String emptyHint = 'Add skills under .meerai/skills/<id>/SKILL.md or .agents/skills/<id>/SKILL.md.',
}) async {
  if (skills.isEmpty) {
    await showDialog<void>(
      context: context,
      builder: (dialogContext) => FormDialog(
        title: title,
        icon: Icons.auto_awesome_outlined,
        maxWidth: 460,
        body: Text(
          emptyHint,
          style: TextStyle(
            fontSize: 13.5,
            color: AppColors.of(dialogContext).mutedForeground,
          ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(dialogContext).pop(),
            child: const Text('Close'),
          ),
        ],
      ),
    );
    return;
  }

  final picked = await showDialog<ChatSkillItem>(
    context: context,
    builder: (_) => QuickPickDialog<ChatSkillItem>(
      dialogKey: const Key('skills-picker-dialog'),
      searchKey: const Key('skills-picker-search'),
      title: title,
      searchHint: 'Search skills…',
      emptyText: 'No matching skills.',
      items: skills,
      filter: (item, query) =>
          item.id.toLowerCase().contains(query) ||
          item.description.toLowerCase().contains(query) ||
          item.source.toLowerCase().contains(query),
      titleOf: (item) => item.id,
      subtitleOf: (item) {
        final parts = <String>[
          if (item.source.isNotEmpty) item.source,
          if (!item.modelInvocable) 'manual only',
          if (item.description.isNotEmpty) item.description,
        ];
        return parts.join(' · ');
      },
      iconOf: (_) => Icons.auto_awesome_outlined,
      itemKeyOf: (item) => Key('skill-picker-item-${item.id}'),
    ),
  );
  if (picked != null) {
    onApplySkill(picked);
  }
}

Future<void> showChatHelpDialog(
  BuildContext context, {
  required String title,
  required List<ChatSlashCommand> commands,
  required List<ChatSkillItem> skills,
  ValueChanged<ChatSlashCommand>? onPickCommand,
  ValueChanged<ChatSkillItem>? onApplySkill,
}) async {
  final grouped = <String, List<ChatSlashCommand>>{};
  for (final cmd in commands) {
    grouped.putIfAbsent(cmd.group, () => []).add(cmd);
  }

  await showDialog<void>(
    context: context,
    builder: (dialogContext) {
      final colors = AppColors.of(dialogContext);
      return FormDialog(
        title: title,
        icon: Icons.terminal,
        maxWidth: 520,
        body: ConstrainedBox(
          constraints: const BoxConstraints(maxHeight: 420),
          child: SingleChildScrollView(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                for (final entry in grouped.entries) ...[
                  Padding(
                    padding: const EdgeInsets.only(top: 6, bottom: 4),
                    child: Text(
                      entry.key.toUpperCase(),
                      style: TextStyle(
                        fontSize: 12.5,
                        fontWeight: FontWeight.w600,
                        letterSpacing: 0.6,
                        color: colors.mutedForeground,
                      ),
                    ),
                  ),
                  for (final cmd in entry.value)
                    TapSurface(
                      borderRadius: AppRadii.radiusSm,
                      onTap: onPickCommand == null
                          ? null
                          : () {
                              Navigator.of(dialogContext).pop();
                              onPickCommand(cmd);
                            },
                      child: Padding(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 6,
                          vertical: 5,
                        ),
                        child: Row(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            ConstrainedBox(
                              constraints: const BoxConstraints(maxWidth: 260),
                              child: Text(
                                cmd.displayLabel,
                                style: AppTypography.monoStyle(
                                  13.5,
                                  fontWeight: FontWeight.w600,
                                ),
                              ),
                            ),
                            const SizedBox(width: 10),
                            Expanded(
                              child: Text(
                                cmd.description,
                                style: TextStyle(
                                  fontSize: 13.5,
                                  color: colors.mutedForeground,
                                ),
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                ],
                if (skills.isNotEmpty) ...[
                  const SizedBox(height: 10),
                  Padding(
                    padding: const EdgeInsets.only(bottom: 4),
                    child: Text(
                      'DISCOVERED SKILLS',
                      style: TextStyle(
                        fontSize: 12.5,
                        fontWeight: FontWeight.w600,
                        letterSpacing: 0.6,
                        color: colors.mutedForeground,
                      ),
                    ),
                  ),
                  for (final skill in skills)
                    TapSurface(
                      borderRadius: AppRadii.radiusSm,
                      onTap: onApplySkill == null
                          ? null
                          : () {
                              Navigator.of(dialogContext).pop();
                              onApplySkill(skill);
                            },
                      child: Padding(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 6,
                          vertical: 5,
                        ),
                        child: Row(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Icon(
                              Icons.auto_awesome_outlined,
                              size: 13,
                              color: colors.mutedForeground,
                            ),
                            const SizedBox(width: 6),
                            Text(
                              '@skill/${skill.id}',
                              style: AppTypography.monoStyle(
                                13.0,
                                fontWeight: FontWeight.w600,
                              ),
                            ),
                            if (skill.source.isNotEmpty) ...[
                              const SizedBox(width: 6),
                              Text(
                                skill.source,
                                style: TextStyle(
                                  fontSize: 12.0,
                                  color: colors.mutedForeground,
                                ),
                              ),
                            ],
                            if (skill.description.isNotEmpty) ...[
                              const SizedBox(width: 8),
                              Expanded(
                                child: Text(
                                  skill.description,
                                  overflow: TextOverflow.ellipsis,
                                  style: TextStyle(
                                    fontSize: 13.0,
                                    color: colors.mutedForeground,
                                  ),
                                ),
                              ),
                            ],
                          ],
                        ),
                      ),
                    ),
                ],
              ],
            ),
          ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(dialogContext).pop(),
            child: const Text('Close'),
          ),
        ],
      );
    },
  );
}
