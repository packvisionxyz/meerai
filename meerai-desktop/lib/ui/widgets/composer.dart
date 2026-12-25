import 'dart:io';
import 'dart:math' as math;

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:path/path.dart' as p;

import '../../api/protocol_models.dart';
import '../../shell/file_drop_service.dart';
import '../../theme/app_theme.dart';
import 'app_icons.dart';
import 'context_ring.dart';
import 'file_drop_zone.dart';
import 'popup_menu.dart';
import 'shells.dart';
import 'tap_surface.dart';

const Set<String> _imageExtensions = {
  '.png',
  '.jpg',
  '.jpeg',
  '.webp',
  '.gif',
  '.bmp',
};

enum _AttachMenuAction { image, file, folder, search }

bool _isImageAttachment(String path) {
  return _imageExtensions.contains(p.extension(path).toLowerCase());
}

String _attachmentLabel(String path) {
  final base = p.basename(path);
  return base.isNotEmpty ? base : path;
}

class AutocompleteItem {
  const AutocompleteItem({
    required this.title,
    this.subtitle = '',
    required this.insertText,
    this.icon,
    this.badge,
    this.isMonospace = true,
  });

  final String title;
  final String subtitle;
  final String insertText;
  final IconData? icon;
  final String? badge;
  final bool isMonospace;
}

class ComposerQueueConfig {
  const ComposerQueueConfig({
    this.prompts = const <String>[],
    this.onSteer,
    this.onEdit,
    this.onRemove,
  });

  final List<String> prompts;
  final ValueChanged<int>? onSteer;
  final ValueChanged<int>? onEdit;
  final ValueChanged<int>? onRemove;
}

class ComposerAttachmentsConfig {
  const ComposerAttachmentsConfig({
    this.items = const <String>[],
    this.onAdd,
    this.onAttachImage,
    this.onAttachFile,
    this.onAttachFolder,
    this.onSearchFiles,
    this.onFilesDropped,
    this.onRemove,
  });

  final List<String> items;
  final VoidCallback? onAdd;
  final VoidCallback? onAttachImage;
  final VoidCallback? onAttachFile;
  final VoidCallback? onAttachFolder;
  final VoidCallback? onSearchFiles;
  final ValueChanged<List<String>>? onFilesDropped;
  final ValueChanged<String>? onRemove;

  bool get hasGranularAttach =>
      onAttachImage != null ||
      onAttachFile != null ||
      onAttachFolder != null ||
      onSearchFiles != null;
}

class ComposerAutocompleteConfig {
  const ComposerAutocompleteConfig({
    this.items = const <AutocompleteItem>[],
    this.popupKey,
    this.onSelect,
    this.onDismiss,
  });

  final List<AutocompleteItem> items;
  final Key? popupKey;
  final ValueChanged<AutocompleteItem>? onSelect;
  final VoidCallback? onDismiss;
}

class ComposerDiagnosticsConfig {
  const ComposerDiagnosticsConfig({
    this.contextBreakdown,
    this.metrics,
    this.onOpenDiagnose,
    this.contextButtonKey,
  });

  final Map<String, dynamic>? contextBreakdown;
  final AgentTurnMetrics? metrics;
  final VoidCallback? onOpenDiagnose;
  final Key? contextButtonKey;

  bool get isVisible =>
      contextBreakdown != null || metrics != null || onOpenDiagnose != null;
}

class Composer extends StatefulWidget {
  const Composer({
    super.key,
    required this.controller,
    this.focusNode,
    this.inputKey,
    required this.hintText,
    this.enabled = true,
    this.sendEnabled = true,
    this.isRunning = false,
    this.isSending = false,
    this.allowQueueWhileRunning = false,
    required this.onSend,
    this.onStop,
    this.sendButtonKey,
    this.stopButtonKey,
    this.queue = const ComposerQueueConfig(),
    this.attachments = const ComposerAttachmentsConfig(),
    this.autocomplete = const ComposerAutocompleteConfig(),
    this.diagnostics = const ComposerDiagnosticsConfig(),
    this.headerBar,
    this.leadingControls = const <Widget>[],
    this.trailingControls = const <Widget>[],
    this.maxWidth = 760,
    this.footerHint,
  });

  final TextEditingController controller;
  final FocusNode? focusNode;
  final Key? inputKey;
  final String hintText;
  final bool enabled;
  final bool sendEnabled;
  final bool isRunning;
  final bool isSending;
  final bool allowQueueWhileRunning;
  final VoidCallback onSend;
  final VoidCallback? onStop;
  final Key? sendButtonKey;
  final Key? stopButtonKey;
  final ComposerQueueConfig queue;
  final ComposerAttachmentsConfig attachments;
  final ComposerAutocompleteConfig autocomplete;
  final ComposerDiagnosticsConfig diagnostics;
  final Widget? headerBar;
  final List<Widget> leadingControls;
  final List<Widget> trailingControls;
  final double maxWidth;
  final String? footerHint;

  @override
  State<Composer> createState() => _ComposerState();
}

class _ComposerState extends State<Composer> {
  final Object _dropTargetId = Object();
  final ScrollController _autocompleteScrollCtrl = ScrollController();
  FocusNode? _ownedFocusNode;
  bool _focused = false;
  bool _isDraggingFiles = false;
  bool _isDropHovered = false;
  bool _dropRegistered = false;
  bool _routeIsCurrent = true;
  bool _tickerEnabled = true;
  bool _queuedExpanded = true;
  int _selectedIndex = 0;

  FocusNode get _effectiveFocusNode => widget.focusNode ?? _ownedFocusNode!;

  bool get _hasGranularAttach => widget.attachments.hasGranularAttach;

  bool get _shouldListenForDrops =>
      widget.enabled && widget.attachments.onFilesDropped != null;

  bool get _isDropTargetActive {
    if (!mounted || !widget.enabled) return false;
    return _routeIsCurrent && _tickerEnabled;
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final route = ModalRoute.of(context);
    _routeIsCurrent = route?.isCurrent ?? true;
    _tickerEnabled = TickerMode.valuesOf(context).enabled;
    final dropState = DesktopFileDropService.instance.state.value;
    final canHighlight = _shouldListenForDrops && _isDropTargetActive;
    _isDraggingFiles = canHighlight && dropState.isDragging;
    _isDropHovered =
        _isDraggingFiles && dropState.activeTargetId == _dropTargetId;
  }

  bool _hitTestDrop(Offset globalPosition) {
    if (!mounted) return false;
    final renderObject = context.findRenderObject();
    if (renderObject is! RenderBox ||
        !renderObject.attached ||
        !renderObject.hasSize) {
      return false;
    }
    final topLeft = renderObject.localToGlobal(Offset.zero);
    return (topLeft & renderObject.size).contains(globalPosition);
  }

  void _onDropStateChanged() {
    final dropState = DesktopFileDropService.instance.state.value;
    final canHighlight = _shouldListenForDrops && _isDropTargetActive;
    final dragging = canHighlight && dropState.isDragging;
    final hovered = dragging && dropState.activeTargetId == _dropTargetId;
    if (mounted &&
        (_isDraggingFiles != dragging || _isDropHovered != hovered)) {
      setState(() {
        _isDraggingFiles = dragging;
        _isDropHovered = hovered;
      });
    }
  }

  void _syncDropListener() {
    if (_shouldListenForDrops) {
      final entry = DesktopFileDropTargetEntry(
        id: _dropTargetId,
        isActive: () => _isDropTargetActive,
        hitTest: _hitTestDrop,
        priority: 1,
        isFallback: true,
        onDrop: (payload) =>
            widget.attachments.onFilesDropped?.call(payload.paths),
      );
      if (_dropRegistered) {
        DesktopFileDropService.instance.updateTarget(entry);
      } else {
        DesktopFileDropService.instance.register(entry);
        DesktopFileDropService.instance.state.addListener(_onDropStateChanged);
        _dropRegistered = true;
      }
      _onDropStateChanged();
    } else if (_dropRegistered) {
      DesktopFileDropService.instance.state.removeListener(_onDropStateChanged);
      DesktopFileDropService.instance.unregister(_dropTargetId);
      _dropRegistered = false;
      _isDraggingFiles = false;
      _isDropHovered = false;
    }
  }

  @override
  void initState() {
    super.initState();
    if (widget.focusNode == null) {
      _ownedFocusNode = FocusNode();
    }
    _effectiveFocusNode.addListener(_onFocusChanged);
    _focused = _effectiveFocusNode.hasFocus;
    _syncDropListener();
  }

  @override
  void didUpdateWidget(covariant Composer oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.focusNode != widget.focusNode) {
      final oldNode = oldWidget.focusNode ?? _ownedFocusNode;
      oldNode?.removeListener(_onFocusChanged);
      if (widget.focusNode == null && _ownedFocusNode == null) {
        _ownedFocusNode = FocusNode();
      } else if (widget.focusNode != null && _ownedFocusNode != null) {
        _ownedFocusNode!.dispose();
        _ownedFocusNode = null;
      }
      _effectiveFocusNode.addListener(_onFocusChanged);
      _focused = _effectiveFocusNode.hasFocus;
    }
    if (_selectedIndex >= widget.autocomplete.items.length) {
      _selectedIndex = 0;
    }
    if (oldWidget.queue.prompts.isEmpty && widget.queue.prompts.isNotEmpty) {
      _queuedExpanded = true;
    }
    if (oldWidget.enabled != widget.enabled ||
        oldWidget.attachments.onFilesDropped !=
            widget.attachments.onFilesDropped) {
      _syncDropListener();
    }
  }

  @override
  void dispose() {
    if (_dropRegistered) {
      DesktopFileDropService.instance.state.removeListener(_onDropStateChanged);
      DesktopFileDropService.instance.unregister(_dropTargetId);
      _dropRegistered = false;
    }
    _effectiveFocusNode.removeListener(_onFocusChanged);
    _ownedFocusNode?.dispose();
    _autocompleteScrollCtrl.dispose();
    super.dispose();
  }

  void _scrollAutocompleteToSelected() {
    if (!_autocompleteScrollCtrl.hasClients) return;
    const estimatedRowExtent = 34.0;
    final targetTop = _selectedIndex * estimatedRowExtent;
    final targetBottom = targetTop + estimatedRowExtent;
    final offset = _autocompleteScrollCtrl.offset;
    final viewport = _autocompleteScrollCtrl.position.viewportDimension;
    if (targetTop < offset) {
      _autocompleteScrollCtrl.jumpTo(
        targetTop.clamp(0.0, _autocompleteScrollCtrl.position.maxScrollExtent),
      );
    } else if (targetBottom > offset + viewport) {
      _autocompleteScrollCtrl.jumpTo(
        (targetBottom - viewport).clamp(
          0.0,
          _autocompleteScrollCtrl.position.maxScrollExtent,
        ),
      );
    }
  }

  void _onFocusChanged() {
    final hasFocus = _effectiveFocusNode.hasFocus;
    if (hasFocus != _focused && mounted) {
      setState(() => _focused = hasFocus);
    }
  }

  KeyEventResult _handleKeyEvent(FocusNode node, KeyEvent event) {
    if (event is! KeyDownEvent && event is! KeyRepeatEvent) {
      return KeyEventResult.ignored;
    }
    final key = event.logicalKey;
    final items = widget.autocomplete.items;
    final composing = widget.controller.value.composing;
    final isComposing = composing.isValid && !composing.isCollapsed;

    if (items.isNotEmpty) {
      if (key == LogicalKeyboardKey.arrowDown) {
        setState(() {
          _selectedIndex = (_selectedIndex + 1) % items.length;
        });
        _scrollAutocompleteToSelected();
        return KeyEventResult.handled;
      }
      if (key == LogicalKeyboardKey.arrowUp) {
        setState(() {
          _selectedIndex = (_selectedIndex - 1 + items.length) % items.length;
        });
        _scrollAutocompleteToSelected();
        return KeyEventResult.handled;
      }
      if (key == LogicalKeyboardKey.escape) {
        widget.autocomplete.onDismiss?.call();
        return KeyEventResult.handled;
      }
      if (!isComposing &&
          (key == LogicalKeyboardKey.tab ||
              key == LogicalKeyboardKey.enter ||
              key == LogicalKeyboardKey.numpadEnter)) {
        final item = items[_selectedIndex.clamp(0, items.length - 1)];
        widget.autocomplete.onSelect?.call(item);
        return KeyEventResult.handled;
      }
    }

    if (event is KeyDownEvent) {
      if (key == LogicalKeyboardKey.escape &&
          widget.isRunning &&
          widget.controller.text.trim().isEmpty &&
          widget.onStop != null) {
        widget.onStop!();
        return KeyEventResult.handled;
      }
      if (!isComposing &&
          (key == LogicalKeyboardKey.enter ||
              key == LogicalKeyboardKey.numpadEnter)) {
        final keyboard = HardwareKeyboard.instance;
        final isCmdOrCtrlSend =
            (keyboard.isMetaPressed || keyboard.isControlPressed) &&
            !keyboard.isAltPressed &&
            !keyboard.isShiftPressed;
        final isPlainEnter =
            !keyboard.isShiftPressed &&
            !keyboard.isControlPressed &&
            !keyboard.isMetaPressed &&
            !keyboard.isAltPressed;
        if ((isPlainEnter || isCmdOrCtrlSend) &&
            widget.enabled &&
            widget.sendEnabled &&
            !widget.isSending &&
            (!widget.isRunning || widget.allowQueueWhileRunning)) {
          widget.onSend();
          return KeyEventResult.handled;
        }
      }
    }
    return KeyEventResult.ignored;
  }

  Widget _buildAttachButton(AppColors colors) {
    final iconColor = widget.enabled
        ? colors.secondaryForeground
        : colors.mutedForeground.withValues(alpha: 0.45);
    if (_hasGranularAttach) {
      return PopupMenu<_AttachMenuAction>(
        key: const Key('composer-attach-button'),
        enabled: widget.enabled,
        tooltip: 'Attach',
        borderRadius: AppRadii.radiusFull,
        onSelected: (action) {
          switch (action) {
            case _AttachMenuAction.image:
              widget.attachments.onAttachImage?.call();
            case _AttachMenuAction.file:
              widget.attachments.onAttachFile?.call();
            case _AttachMenuAction.folder:
              widget.attachments.onAttachFolder?.call();
            case _AttachMenuAction.search:
              widget.attachments.onSearchFiles?.call();
          }
        },
        items: [
          if (widget.attachments.onAttachImage != null)
            const MenuItem(
              itemKey: Key('composer-attach-image'),
              value: _AttachMenuAction.image,
              icon: Icons.image_outlined,
              label: 'Attach image…',
            ),
          if (widget.attachments.onAttachFile != null)
            const MenuItem(
              itemKey: Key('composer-attach-file'),
              value: _AttachMenuAction.file,
              icon: Icons.attach_file,
              label: 'Attach file…',
            ),
          if (widget.attachments.onAttachFolder != null)
            const MenuItem(
              itemKey: Key('composer-attach-folder'),
              value: _AttachMenuAction.folder,
              icon: Icons.folder_open_outlined,
              label: 'Attach folder…',
            ),
          if (widget.attachments.onSearchFiles != null)
            const MenuItem(
              itemKey: Key('composer-attach-search'),
              value: _AttachMenuAction.search,
              icon: Icons.search,
              label: 'Search workspace files…',
            ),
        ],
        child: Container(
          width: 28,
          height: 28,
          decoration: BoxDecoration(borderRadius: AppRadii.radiusFull),
          child: Center(child: Icon(Icons.add, size: 18, color: iconColor)),
        ),
      );
    }

    return IconButton(
      key: const Key('composer-attach-button'),
      tooltip: 'Attach file',
      onPressed: widget.enabled ? widget.attachments.onAdd : null,
      icon: Icon(Icons.add, size: 18, color: iconColor),
      constraints: const BoxConstraints.tightFor(width: 28, height: 28),
      padding: EdgeInsets.zero,
    );
  }

  Widget _buildAttachmentsRow(AppColors colors) {
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(4, 2, 4, 10),
          child: Wrap(
            spacing: 8,
            runSpacing: 8,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              for (final path in widget.attachments.items)
                if (_isImageAttachment(path))
                  _ImageAttachmentThumbnail(
                    path: path,
                    colors: colors,
                    onRemove: widget.attachments.onRemove == null
                        ? null
                        : () => widget.attachments.onRemove!(path),
                  )
                else
                  _FileAttachmentChip(
                    path: path,
                    colors: colors,
                    onRemove: widget.attachments.onRemove == null
                        ? null
                        : () => widget.attachments.onRemove!(path),
                  ),
            ],
          ),
        ),
        Divider(
          key: const Key('composer-attachments-divider'),
          height: 1,
          thickness: 1,
          color: colors.hairline,
        ),
        const SizedBox(height: 8),
      ],
    );
  }

  Widget _buildQueuedMessagesPanel(AppColors colors) {
    final isLight = colors.brightness == Brightness.light;
    final count = widget.queue.prompts.length;
    return Center(
      child: ConstrainedBox(
        constraints: BoxConstraints(maxWidth: widget.maxWidth),
        child: Padding(
          padding: const EdgeInsets.fromLTRB(
            AppSpacing.xl + 6,
            0,
            AppSpacing.xl + 6,
            6,
          ),
          child: Container(
            key: const Key('composer-queued-panel'),
            decoration: BoxDecoration(
              color: isLight ? colors.surfaceElevated : colors.composerOuter,
              borderRadius: AppRadii.radiusXl,
              border: Border.all(color: colors.border),
              boxShadow: [
                BoxShadow(
                  blurRadius: isLight ? 10 : 16,
                  offset: const Offset(0, 3),
                  color: colors.composerShadow,
                ),
              ],
            ),
            clipBehavior: Clip.antiAlias,
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Material(
                  color: Colors.transparent,
                  child: MouseRegion(
                    cursor: SystemMouseCursors.click,
                    child: GestureDetector(
                      behavior: HitTestBehavior.opaque,
                      onTap: () =>
                          setState(() => _queuedExpanded = !_queuedExpanded),
                      child: Padding(
                        padding: const EdgeInsets.fromLTRB(14, 9, 10, 9),
                        child: Row(
                          children: [
                            Text(
                              'Queued Messages',
                              style: TextStyle(
                                fontSize: 12.5,
                                fontWeight: FontWeight.w500,
                                color: colors.foreground,
                              ),
                            ),
                            const SizedBox(width: 7),
                            Container(
                              key: const Key('composer-queued-count'),
                              constraints: const BoxConstraints(
                                minWidth: 18,
                                minHeight: 18,
                              ),
                              padding: const EdgeInsets.symmetric(
                                horizontal: 5,
                              ),
                              alignment: Alignment.center,
                              decoration: BoxDecoration(
                                color: colors.secondary,
                                borderRadius: AppRadii.radiusFull,
                              ),
                              child: Text(
                                '$count',
                                style: TextStyle(
                                  fontSize: 11,
                                  fontWeight: FontWeight.w500,
                                  color: colors.secondaryForeground,
                                  fontFeatures: AppTypography.tabularFeatures,
                                ),
                              ),
                            ),
                            const SizedBox(width: 8),
                            Expanded(
                              child: Text(
                                'Sends after agent finishes working',
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: TextStyle(
                                  fontSize: 12.5,
                                  color: colors.mutedForeground,
                                ),
                              ),
                            ),
                            const SizedBox(width: 6),
                            _HoverIconButton(
                              buttonKey: const Key('composer-queued-toggle'),
                              tooltip: _queuedExpanded
                                  ? 'Collapse queued messages'
                                  : 'Expand queued messages',
                              onTap: () => setState(
                                () => _queuedExpanded = !_queuedExpanded,
                              ),
                              iconWidget: AnimatedRotation(
                                turns: _queuedExpanded ? 0.0 : 0.5,
                                duration: const Duration(milliseconds: 140),
                                child: ChevronIcon(
                                  direction: ChevronDirection.down,
                                  size: 15,
                                  color: colors.mutedForeground,
                                ),
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                  ),
                ),
                AnimatedCrossFade(
                  duration: const Duration(milliseconds: 140),
                  crossFadeState: _queuedExpanded
                      ? CrossFadeState.showFirst
                      : CrossFadeState.showSecond,
                  firstChild: Padding(
                    padding: const EdgeInsets.fromLTRB(14, 2, 10, 10),
                    child: Column(
                      mainAxisSize: MainAxisSize.min,
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        for (var i = 0; i < count; i++) ...[
                          if (i > 0) const SizedBox(height: 6),
                          Row(
                            key: Key('composer-queued-item-$i'),
                            crossAxisAlignment: CrossAxisAlignment.center,
                            children: [
                              Expanded(
                                child: Text(
                                  widget.queue.prompts[i],
                                  maxLines: 2,
                                  overflow: TextOverflow.ellipsis,
                                  style: TextStyle(
                                    fontSize: 13.5,
                                    fontWeight: FontWeight.w500,
                                    height: 1.4,
                                    color: colors.foregroundStrong,
                                  ),
                                ),
                              ),
                              const SizedBox(width: 10),
                              if (widget.queue.onSteer != null)
                                _HoverIconButton(
                                  buttonKey: Key('composer-queued-steer-$i'),
                                  tooltip: 'Send now',
                                  icon: Icons.arrow_forward,
                                  iconSize: 15,
                                  onTap: () => widget.queue.onSteer!(i),
                                ),
                              if (widget.queue.onEdit != null)
                                _HoverIconButton(
                                  buttonKey: Key('composer-queued-edit-$i'),
                                  tooltip: 'Edit queued message',
                                  icon: Icons.edit_outlined,
                                  iconSize: 14.5,
                                  onTap: () => widget.queue.onEdit!(i),
                                ),
                              if (widget.queue.onRemove != null)
                                _HoverIconButton(
                                  buttonKey: Key('composer-queued-remove-$i'),
                                  tooltip: 'Remove queued message',
                                  icon: Icons.delete_outline,
                                  iconSize: 15,
                                  hoverForegroundColor: colors.destructive,
                                  onTap: () => widget.queue.onRemove!(i),
                                ),
                            ],
                          ),
                        ],
                      ],
                    ),
                  ),
                  secondChild: const SizedBox.shrink(),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final showSend = !widget.isRunning || widget.allowQueueWhileRunning;
    final canSend = widget.enabled && widget.sendEnabled && !widget.isSending;
    final showAttachButton =
        _hasGranularAttach || widget.attachments.onAdd != null;
    final showContextButton = widget.diagnostics.isVisible;

    final dropHighlighted =
        _isDraggingFiles || FileDropScope.isHighlightedOf(context);
    final composerShell = ComposerShell(
      headerBar: widget.headerBar,
      maxWidth: widget.maxWidth,
      focused: _focused,
      dropHighlighted: dropHighlighted,
      hint: widget.footerHint,
      input: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        mainAxisSize: MainAxisSize.min,
        children: [
          if (widget.attachments.items.isNotEmpty) _buildAttachmentsRow(colors),
          Focus(
            onKeyEvent: _handleKeyEvent,
            child: Padding(
              padding: const EdgeInsets.fromLTRB(2, 2, 4, 2),
              child: () {
                final textField = TextField(
                  key: widget.inputKey,
                  controller: widget.controller,
                  focusNode: _effectiveFocusNode,
                  enabled: widget.enabled,
                  minLines: 1,
                  maxLines: 7,
                  cursorWidth: 1.25,
                  cursorOpacityAnimates: true,
                  cursorRadius: const Radius.circular(0.75),
                  cursorColor: colors.brightness == Brightness.dark
                      ? Colors.white
                      : colors.foreground,
                  keyboardType: TextInputType.multiline,
                  textInputAction: TextInputAction.newline,
                  style: TextStyle(
                    fontSize: 14.0,
                    height: 1.48,
                    letterSpacing: 0.0,
                    color: colors.foreground,
                  ),
                  decoration: InputDecoration(
                    border: InputBorder.none,
                    enabledBorder: InputBorder.none,
                    focusedBorder: InputBorder.none,
                    disabledBorder: InputBorder.none,
                    filled: false,
                    isDense: true,
                    constraints: const BoxConstraints(minHeight: 30),
                    contentPadding: const EdgeInsets.symmetric(vertical: 4),
                    hintText: widget.hintText,
                    hintStyle: TextStyle(
                      fontSize: 14.0,
                      letterSpacing: 0.0,
                      color: colors.mutedForeground.withValues(alpha: 0.85),
                    ),
                  ),
                );
                final theme = Theme.of(context);
                if (theme.platform == TargetPlatform.macOS) {
                  return Theme(
                    data: theme.copyWith(platform: TargetPlatform.linux),
                    child: textField,
                  );
                }
                return textField;
              }(),
            ),
          ),
        ],
      ),
      controls: Row(
        children: [
          if (showAttachButton) ...[
            _buildAttachButton(colors),
            const SizedBox(width: 6),
          ],
          Expanded(
            child: SingleChildScrollView(
              scrollDirection: Axis.horizontal,
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: widget.leadingControls,
              ),
            ),
          ),
          const SizedBox(width: 8),
          if (widget.trailingControls.isNotEmpty) ...[
            ...widget.trailingControls,
            const SizedBox(width: 6),
          ],
          if (showContextButton) ...[
            ContextPopoverButton(
              buttonKey:
                  widget.diagnostics.contextButtonKey ??
                  const Key('composer-context-progress'),
              contextBreakdown: widget.diagnostics.contextBreakdown,
              metrics: widget.diagnostics.metrics,
              isRunning: widget.isRunning,
              onOpenFullDiagnostics: widget.diagnostics.onOpenDiagnose,
            ),
            const SizedBox(width: 8),
          ] else if (widget.trailingControls.isNotEmpty)
            const SizedBox(width: 2),
          if (showSend)
            ValueListenableBuilder<TextEditingValue>(
              valueListenable: widget.controller,
              builder: (context, value, _) {
                final hasDraft =
                    value.text.trim().isNotEmpty ||
                    widget.attachments.items.isNotEmpty;
                final showSendCircle =
                    !widget.isRunning ||
                    (widget.allowQueueWhileRunning && hasDraft);
                if (!showSendCircle) {
                  return const SizedBox.shrink();
                }
                final activeSend = canSend && hasDraft;
                final bgColor = activeSend
                    ? colors.primary
                    : colors.foreground.withValues(
                        alpha: canSend ? 0.12 : 0.06,
                      );
                final hoverBgColor = activeSend
                    ? Color.alphaBlend(
                        colors.primaryForeground.withValues(alpha: 0.14),
                        colors.primary,
                      )
                    : colors.foreground.withValues(alpha: 0.18);
                final fgColor = activeSend
                    ? colors.primaryForeground
                    : colors.foreground.withValues(
                        alpha: canSend ? 0.55 : 0.28,
                      );
                final hoverFgColor = activeSend
                    ? colors.primaryForeground
                    : colors.foreground;
                return Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    _ComposerCircleButton(
                      buttonKey: widget.sendButtonKey,
                      tooltip: widget.isRunning ? 'Queue' : 'Send',
                      color: bgColor,
                      hoverColor: hoverBgColor,
                      onTap: canSend ? widget.onSend : null,
                      builder: (hovered) => Icon(
                        widget.isRunning
                            ? Icons.playlist_add
                            : Icons.arrow_upward,
                        size: 16,
                        color: (hovered && canSend) ? hoverFgColor : fgColor,
                      ),
                    ),
                    if (widget.isRunning && widget.onStop != null)
                      const SizedBox(width: 8),
                  ],
                );
              },
            ),
          if (widget.isRunning && widget.onStop != null)
            _ComposerCircleButton(
              buttonKey: widget.stopButtonKey,
              tooltip: 'Stop',
              color: colors.brightness == Brightness.dark
                  ? colors.accent
                  : colors.secondary,
              hoverColor: Color.alphaBlend(
                colors.destructive.withValues(alpha: 0.16),
                colors.brightness == Brightness.dark
                    ? colors.accent
                    : colors.secondary,
              ),
              onTap: widget.onStop,
              builder: (_) => Container(
                width: 10,
                height: 10,
                decoration: BoxDecoration(
                  color: colors.destructive,
                  borderRadius: BorderRadius.circular(2.5),
                ),
              ),
            ),
        ],
      ),
    );

    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (widget.autocomplete.items.isNotEmpty)
          Center(
            child: ConstrainedBox(
              constraints: BoxConstraints(maxWidth: widget.maxWidth),
              child: Padding(
                padding: const EdgeInsets.fromLTRB(
                  AppSpacing.lg,
                  0,
                  AppSpacing.lg,
                  AppSpacing.xs,
                ),
                child: Container(
                  key: widget.autocomplete.popupKey,
                  constraints: const BoxConstraints(maxHeight: 240),
                  decoration: BoxDecoration(
                    color: colors.popover,
                    borderRadius: AppRadii.radiusLg,
                    border: Border.all(color: colors.modalEdge),
                    boxShadow: [
                      BoxShadow(
                        blurRadius: 20,
                        offset: const Offset(0, 6),
                        color: colors.ambientShadow,
                      ),
                    ],
                  ),
                  clipBehavior: Clip.antiAlias,
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      Flexible(
                        child: ListView.builder(
                          controller: _autocompleteScrollCtrl,
                          shrinkWrap: true,
                          padding: const EdgeInsets.all(6),
                          itemCount: widget.autocomplete.items.length,
                          itemBuilder: (context, index) {
                            final item = widget.autocomplete.items[index];
                            final selected =
                                index ==
                                _selectedIndex.clamp(
                                  0,
                                  widget.autocomplete.items.length - 1,
                                );
                            return TapSurface(
                              borderRadius: AppRadii.radiusSm,
                              selected: selected,
                              selectedColor: colors.sidebarAccent,
                              semanticLabel: item.title,
                              semanticHint: item.subtitle.isEmpty
                                  ? null
                                  : item.subtitle,
                              onTap: () =>
                                  widget.autocomplete.onSelect?.call(item),
                              onHoverChanged: (hovering) {
                                if (hovering && _selectedIndex != index) {
                                  setState(() => _selectedIndex = index);
                                }
                              },
                              child: Padding(
                                padding: const EdgeInsets.symmetric(
                                  horizontal: 10,
                                  vertical: 7,
                                ),
                                child: LayoutBuilder(
                                  builder: (context, constraints) {
                                    final hasSubtitle =
                                        item.subtitle.isNotEmpty;
                                    final hasBadge =
                                        item.badge != null &&
                                        item.badge!.isNotEmpty;
                                    final titleText = Text(
                                      item.title,
                                      maxLines: 1,
                                      overflow: TextOverflow.ellipsis,
                                      style: item.isMonospace
                                          ? AppTypography.monoStyle(
                                              13.5,
                                              color: colors.foreground,
                                              fontWeight: FontWeight.w600,
                                            )
                                          : TextStyle(
                                              fontSize: 13.5,
                                              fontWeight: FontWeight.w600,
                                              color: colors.foreground,
                                            ),
                                    );
                                    return Row(
                                      children: [
                                        if (item.icon != null) ...[
                                          Icon(
                                            item.icon,
                                            size: 14,
                                            color: selected
                                                ? colors.foreground
                                                : colors.mutedForeground,
                                          ),
                                          const SizedBox(width: 8),
                                        ],
                                        if (!hasSubtitle && !hasBadge)
                                          Expanded(child: titleText)
                                        else
                                          ConstrainedBox(
                                            constraints: BoxConstraints(
                                              maxWidth: math.max(
                                                80.0,
                                                constraints.maxWidth *
                                                    (hasBadge ? 0.55 : 0.65),
                                              ),
                                            ),
                                            child: titleText,
                                          ),
                                        if (hasSubtitle) ...[
                                          const SizedBox(width: 10),
                                          Expanded(
                                            child: Text(
                                              item.subtitle,
                                              maxLines: 1,
                                              overflow: TextOverflow.ellipsis,
                                              style: Theme.of(
                                                context,
                                              ).textTheme.bodySmall,
                                            ),
                                          ),
                                        ] else if (hasBadge) ...[
                                          const Spacer(),
                                        ],
                                        if (hasBadge) ...[
                                          const SizedBox(width: 8),
                                          Container(
                                            padding: const EdgeInsets.symmetric(
                                              horizontal: 6,
                                              vertical: 1,
                                            ),
                                            decoration: BoxDecoration(
                                              color: colors.card,
                                              borderRadius: AppRadii.radiusSm,
                                              border: Border.all(
                                                color: colors.border,
                                              ),
                                            ),
                                            child: Text(
                                              item.badge!,
                                              style: TextStyle(
                                                fontSize: 10.5,
                                                color: colors.mutedForeground,
                                              ),
                                            ),
                                          ),
                                        ],
                                      ],
                                    );
                                  },
                                ),
                              ),
                            );
                          },
                        ),
                      ),
                      Container(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 12,
                          vertical: 5,
                        ),
                        color: colors.bandFooter,
                        child: Text(
                          '↑↓ select · Enter/Tab insert · Esc close',
                          style: TextStyle(
                            fontSize: 12,
                            color: colors.mutedForeground,
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
          ),
        if (_isDropHovered)
          Center(
            child: Padding(
              padding: const EdgeInsets.only(bottom: 4),
              child: Container(
                key: const Key('composer-drop-hint'),
                padding: const EdgeInsets.symmetric(
                  horizontal: 12,
                  vertical: 5,
                ),
                decoration: BoxDecoration(
                  color: colors.popover,
                  borderRadius: AppRadii.radiusFull,
                  border: Border.all(
                    color: colors.activeAccent.withValues(alpha: 0.65),
                  ),
                  boxShadow: [
                    BoxShadow(
                      blurRadius: 12,
                      offset: const Offset(0, 3),
                      color: colors.ambientShadow,
                    ),
                  ],
                ),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Icon(
                      Icons.file_upload_outlined,
                      size: 14,
                      color: colors.activeAccent,
                    ),
                    const SizedBox(width: 6),
                    Text(
                      'Drop images, files, or folders to attach',
                      style: TextStyle(
                        fontSize: 12,
                        fontWeight: FontWeight.w500,
                        color: colors.foreground,
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ),
        if (widget.queue.prompts.isNotEmpty)
          _buildQueuedMessagesPanel(colors),
        composerShell,
      ],
    );
  }
}

class _ImageAttachmentThumbnail extends StatelessWidget {
  const _ImageAttachmentThumbnail({
    required this.path,
    required this.colors,
    this.onRemove,
  });

  final String path;
  final AppColors colors;
  final VoidCallback? onRemove;

  Widget _fallback() {
    return Container(
      width: 40,
      height: 40,
      decoration: BoxDecoration(
        color: colors.surfaceInput,
        borderRadius: AppRadii.radiusMd,
        border: Border.all(color: colors.hairline),
      ),
      child: Center(
        child: Icon(
          Icons.image_outlined,
          size: 18,
          color: colors.mutedForeground,
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return Tooltip(
      message: path,
      child: SizedBox(
        width: onRemove != null ? 46 : 40,
        height: onRemove != null ? 46 : 40,
        child: Stack(
          clipBehavior: Clip.none,
          children: [
            Positioned(
              left: 0,
              bottom: 0,
              child: Container(
                width: 40,
                height: 40,
                decoration: BoxDecoration(
                  borderRadius: AppRadii.radiusMd,
                  border: Border.all(color: colors.hairline),
                ),
                clipBehavior: Clip.antiAlias,
                child: Image.file(
                  File(path),
                  width: 40,
                  height: 40,
                  fit: BoxFit.cover,
                  errorBuilder: (_, _, _) => _fallback(),
                ),
              ),
            ),
            if (onRemove != null)
              Positioned(
                top: 0,
                right: 0,
                child: Material(
                  color: colors.popover,
                  shape: CircleBorder(side: BorderSide(color: colors.border)),
                  child: InkWell(
                    customBorder: const CircleBorder(),
                    hoverColor: colors.hoverSurface,
                    onTap: onRemove,
                    child: SizedBox(
                      width: 16,
                      height: 16,
                      child: Icon(
                        Icons.close,
                        size: 10.5,
                        color: colors.foreground,
                      ),
                    ),
                  ),
                ),
              ),
          ],
        ),
      ),
    );
  }
}

class _FileAttachmentChip extends StatelessWidget {
  const _FileAttachmentChip({
    required this.path,
    required this.colors,
    this.onRemove,
  });

  final String path;
  final AppColors colors;
  final VoidCallback? onRemove;

  @override
  Widget build(BuildContext context) {
    final isDir = isDirectoryDropPath(path);
    final isSvg = !isDir && p.extension(path).toLowerCase() == '.svg';
    final label = _attachmentLabel(path);
    final icon = isDir
        ? Icons.folder_outlined
        : isSvg
        ? Icons.image_outlined
        : Icons.insert_drive_file_outlined;

    return Tooltip(
      message: path,
      child: Container(
        height: 28,
        padding: EdgeInsets.only(left: 8, right: onRemove != null ? 4 : 8),
        decoration: BoxDecoration(
          color: colors.surfaceInput,
          borderRadius: AppRadii.radiusMd,
          border: Border.all(color: colors.hairline),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(icon, size: 13.5, color: colors.mutedForeground),
            const SizedBox(width: 5),
            ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 180),
              child: Text(
                label,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: AppTypography.monoStyle(
                  11.5,
                  color: colors.foreground,
                ),
              ),
            ),
            if (onRemove != null) ...[
              const SizedBox(width: 3),
              Material(
                color: Colors.transparent,
                shape: const CircleBorder(),
                child: InkWell(
                  customBorder: const CircleBorder(),
                  hoverColor: colors.hoverSurface,
                  onTap: onRemove,
                  child: Padding(
                    padding: const EdgeInsets.all(2),
                    child: Icon(
                      Icons.close,
                      size: 12.5,
                      color: colors.mutedForeground,
                    ),
                  ),
                ),
              ),
            ],
          ],
        ),
      ),
    );
  }
}

class _HoverIconButton extends StatefulWidget {
  const _HoverIconButton({
    this.buttonKey,
    required this.tooltip,
    this.icon,
    this.iconSize = 15,
    this.iconWidget,
    this.hoverForegroundColor,
    required this.onTap,
  });

  final Key? buttonKey;
  final String tooltip;
  final IconData? icon;
  final double iconSize;
  final Widget? iconWidget;
  final Color? hoverForegroundColor;
  final VoidCallback onTap;

  @override
  State<_HoverIconButton> createState() => _HoverIconButtonState();
}

class _HoverIconButtonState extends State<_HoverIconButton> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final fg = _hovered
        ? (widget.hoverForegroundColor ?? colors.foreground)
        : colors.mutedForeground;
    return Tooltip(
      message: widget.tooltip,
      waitDuration: const Duration(milliseconds: 350),
      child: Semantics(
        button: true,
        label: widget.tooltip,
        child: MouseRegion(
          cursor: SystemMouseCursors.click,
          onEnter: (_) => setState(() => _hovered = true),
          onExit: (_) => setState(() => _hovered = false),
          child: GestureDetector(
            key: widget.buttonKey,
            behavior: HitTestBehavior.opaque,
            onTap: widget.onTap,
            child: AnimatedContainer(
              duration: const Duration(milliseconds: 120),
              curve: Curves.easeOut,
              width: 26,
              height: 26,
              alignment: Alignment.center,
              decoration: BoxDecoration(
                color: _hovered ? colors.hoverSurface : Colors.transparent,
                borderRadius: AppRadii.radiusSm,
              ),
              child:
                  widget.iconWidget ??
                  Icon(widget.icon, size: widget.iconSize, color: fg),
            ),
          ),
        ),
      ),
    );
  }
}

class _ComposerCircleButton extends StatefulWidget {
  const _ComposerCircleButton({
    this.buttonKey,
    required this.tooltip,
    required this.color,
    required this.hoverColor,
    this.onTap,
    required this.builder,
  });

  final Key? buttonKey;
  final String tooltip;
  final Color color;
  final Color hoverColor;
  final VoidCallback? onTap;
  final Widget Function(bool hovered) builder;

  @override
  State<_ComposerCircleButton> createState() => _ComposerCircleButtonState();
}

class _ComposerCircleButtonState extends State<_ComposerCircleButton> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final enabled = widget.onTap != null;
    final activeHover = _hovered && enabled;
    return Tooltip(
      message: widget.tooltip,
      child: Semantics(
        button: true,
        enabled: enabled,
        label: widget.tooltip,
        child: MouseRegion(
          cursor: enabled ? SystemMouseCursors.click : SystemMouseCursors.basic,
          onEnter: (_) => setState(() => _hovered = true),
          onExit: (_) => setState(() => _hovered = false),
          child: AnimatedScale(
            scale: activeHover ? 1.05 : 1.0,
            duration: const Duration(milliseconds: 120),
            curve: Curves.easeOut,
            child: GestureDetector(
              key: widget.buttonKey,
              behavior: HitTestBehavior.opaque,
              onTap: widget.onTap,
              child: AnimatedContainer(
                duration: const Duration(milliseconds: 120),
                curve: Curves.easeOut,
                width: 32,
                height: 32,
                alignment: Alignment.center,
                decoration: BoxDecoration(
                  color: activeHover ? widget.hoverColor : widget.color,
                  shape: BoxShape.circle,
                ),
                child: widget.builder(activeHover),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

enum ComposerChipTone { muted, prominent, filled }

class ComposerChip extends StatefulWidget {
  const ComposerChip({
    super.key,
    required this.label,
    this.leading,
    this.trailing,
    this.onTap,
    this.showChevron = false,
    this.tone = ComposerChipTone.muted,
    this.maxWidth = 220,
    this.tooltip,
  });

  final String label;
  final Widget? leading;
  final Widget? trailing;
  final VoidCallback? onTap;
  final bool showChevron;
  final ComposerChipTone tone;
  final double maxWidth;
  final String? tooltip;

  @override
  State<ComposerChip> createState() => _ComposerChipState();
}

class _ComposerChipState extends State<ComposerChip> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final enabled = widget.onTap != null;
    final baseBg = switch (widget.tone) {
      ComposerChipTone.filled => colors.secondary,
      ComposerChipTone.muted || ComposerChipTone.prominent => Colors.transparent,
    };
    final bg = (_hovered && enabled)
        ? Color.alphaBlend(colors.hoverSurface, baseBg)
        : baseBg;
    final fg = (_hovered && enabled)
        ? colors.foreground
        : switch (widget.tone) {
            ComposerChipTone.muted => colors.mutedForeground,
            ComposerChipTone.prominent ||
            ComposerChipTone.filled => colors.foreground,
          };
    final content = AnimatedContainer(
      duration: const Duration(milliseconds: 120),
      curve: Curves.easeOut,
      height: 28,
      padding: const EdgeInsets.symmetric(horizontal: 8),
      decoration: BoxDecoration(
        color: bg,
        borderRadius: AppRadii.radiusMd,
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          if (widget.leading != null) ...[
            IconTheme(
              data: IconThemeData(size: 14.5, color: fg),
              child: widget.leading!,
            ),
            const SizedBox(width: 6),
          ],
          ConstrainedBox(
            constraints: BoxConstraints(maxWidth: widget.maxWidth),
            child: Text(
              widget.label,
              overflow: TextOverflow.ellipsis,
              style: TextStyle(
                fontSize: 13.0,
                fontWeight: FontWeight.w500,
                color: fg,
              ),
            ),
          ),
          if (widget.trailing != null) ...[
            const SizedBox(width: 6),
            widget.trailing!,
          ],
          if (widget.showChevron) ...[
            const SizedBox(width: 2),
            ChevronIcon(direction: ChevronDirection.down, size: 14, color: fg),
          ],
        ],
      ),
    );
    final interactive = MouseRegion(
      cursor: enabled ? SystemMouseCursors.click : MouseCursor.defer,
      onEnter: enabled ? (_) => setState(() => _hovered = true) : null,
      onExit: enabled ? (_) => setState(() => _hovered = false) : null,
      child: enabled
          ? GestureDetector(
              behavior: HitTestBehavior.opaque,
              onTap: widget.onTap,
              child: content,
            )
          : content,
    );
    return widget.tooltip == null
        ? interactive
        : Tooltip(message: widget.tooltip!, child: interactive);
  }
}

class ComposerHeaderAction extends StatelessWidget {
  const ComposerHeaderAction({
    super.key,
    this.actionKey,
    required this.icon,
    required this.label,
    this.active = false,
    this.tooltip,
    this.onTap,
  });

  final Key? actionKey;
  final IconData icon;
  final String label;
  final bool active;
  final String? tooltip;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final enabled = onTap != null;
    final fg = !enabled
        ? colors.mutedForeground.withValues(alpha: 0.45)
        : active
        ? colors.foreground
        : colors.mutedForeground;
    final button = Material(
      color: active ? colors.sidebarAccent : Colors.transparent,
      borderRadius: AppRadii.radiusSm,
      child: InkWell(
        key: actionKey,
        borderRadius: AppRadii.radiusSm,
        hoverColor: colors.hoverSurface,
        onTap: onTap,
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              Icon(icon, size: 13, color: fg),
              const SizedBox(width: 4),
              Text(label, style: TextStyle(fontSize: 12, color: fg)),
            ],
          ),
        ),
      ),
    );
    if (tooltip != null && tooltip!.isNotEmpty) {
      return Tooltip(message: tooltip!, child: button);
    }
    return button;
  }
}
