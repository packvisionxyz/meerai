import 'package:material_ui/material_ui.dart';

import 'chat_commands.dart';
import 'composer_draft_store.dart';
import 'timeline_list.dart';

class ChatComposerBinding {
  ChatComposerBinding({
    required ComposerDraftStore store,
    required String bootstrapKey,
    bool trackAttachments = true,
    bool Function(String prevKey, String nextKey)? shouldMigrateDraft,
    VoidCallback? onKeySwitched,
    VoidCallback? onChanged,
  }) {
    draft = ComposerDraftBinding(
      controller: textController,
      store: store,
      bootstrapKey: bootstrapKey,
      trackAttachments: trackAttachments,
      shouldMigrateDraft: shouldMigrateDraft,
      onKeySwitched: () {
        autocomplete.clear();
        onKeySwitched?.call();
      },
      onChanged: onChanged,
    );
  }

  final TextEditingController textController = TextEditingController();
  final FocusNode focusNode = FocusNode();
  final ScrollController scrollController = ScrollController();
  final TimelineFoldCache foldCache = TimelineFoldCache();
  final ChatAutocompleteController autocomplete = ChatAutocompleteController();
  late final ComposerDraftBinding draft;

  List<String> get attachments => draft.attachments;

  void attach(String key) => draft.attach(key);

  void syncKey(String key) => draft.syncKey(key);

  void updateStore(ComposerDraftStore store, String key) =>
      draft.updateStore(store, key);

  void addAttachments(
    List<String> paths, {
    required VoidCallback onUpdate,
    bool requestFocus = false,
  }) {
    if (draft.addAttachments(paths)) {
      onUpdate();
    }
    if (requestFocus) {
      focusNode.requestFocus();
    }
  }

  void removeAttachment(String path, {required VoidCallback onUpdate}) {
    if (draft.removeAttachment(path)) {
      onUpdate();
    }
  }

  void replaceText(
    String text, {
    DraftTextInsertMode mode = DraftTextInsertMode.replace,
  }) {
    draft.replaceText(text, focusNode: focusNode, mode: mode);
  }

  void clearAfterSend(String submittedText, {String? sentKey}) {
    draft.clearIfUnchanged(submittedText, draftKey: sentKey);
    autocomplete.clear();
  }

  void dispose() {
    autocomplete.dispose();
    textController.dispose();
    focusNode.dispose();
    scrollController.dispose();
  }
}
