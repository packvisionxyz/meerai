import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';

class AppToastItem {
  const AppToastItem({
    required this.id,
    required this.message,
    this.title,
    this.tone = AppTone.info,
    this.duration,
    this.actionLabel,
    this.onAction,
    this.dedupeKey,
  });

  final String id;
  final String? title;
  final String message;
  final AppTone tone;
  final Duration? duration;
  final String? actionLabel;
  final VoidCallback? onAction;
  final String? dedupeKey;
}

class _ToastTimerEntry {
  _ToastTimerEntry({required this.remaining});

  Duration remaining;
  DateTime? startedAt;
  Timer? timer;
  bool paused = false;
}

class AppToastController extends ChangeNotifier {
  static const int maxVisible = 5;

  final List<AppToastItem> _items = <AppToastItem>[];
  final Map<String, _ToastTimerEntry> _timers = <String, _ToastTimerEntry>{};
  int _nextId = 0;

  List<AppToastItem> get items => List.unmodifiable(_items);

  Duration _resolveDuration(AppTone tone, Duration? explicit, bool hasAction) {
    if (explicit != null) return explicit;
    final base = switch (tone) {
      AppTone.destructive => const Duration(seconds: 8),
      AppTone.warning => const Duration(seconds: 6),
      _ => const Duration(seconds: 4),
    };
    if (hasAction && base < const Duration(seconds: 10)) {
      return const Duration(seconds: 10);
    }
    return base;
  }

  String show({
    required String message,
    String? title,
    AppTone tone = AppTone.info,
    Duration? duration,
    String? actionLabel,
    VoidCallback? onAction,
    String? dedupeKey,
  }) {
    final trimmedMessage = message.trim();
    final effectiveDuration = _resolveDuration(
      tone,
      duration,
      actionLabel != null && onAction != null,
    );
    if (dedupeKey != null && dedupeKey.isNotEmpty) {
      final existingIdx = _items.indexWhere((i) => i.dedupeKey == dedupeKey);
      if (existingIdx >= 0) {
        final existing = _items[existingIdx];
        final updated = AppToastItem(
          id: existing.id,
          title: title,
          message: trimmedMessage,
          tone: tone,
          duration: effectiveDuration,
          actionLabel: actionLabel,
          onAction: onAction,
          dedupeKey: dedupeKey,
        );
        _items[existingIdx] = updated;
        _startTimer(existing.id, effectiveDuration);
        notifyListeners();
        return existing.id;
      }
    }

    final id = 'toast-${++_nextId}';
    final item = AppToastItem(
      id: id,
      title: title,
      message: trimmedMessage,
      tone: tone,
      duration: effectiveDuration,
      actionLabel: actionLabel,
      onAction: onAction,
      dedupeKey: dedupeKey,
    );
    _items.add(item);
    while (_items.length > maxVisible) {
      final removed = _items.removeAt(0);
      _cancelTimer(removed.id);
    }
    _startTimer(id, effectiveDuration);
    notifyListeners();
    return id;
  }

  void _startTimer(String id, Duration duration) {
    _cancelTimer(id);
    if (duration <= Duration.zero) return;
    final entry = _ToastTimerEntry(remaining: duration)
      ..startedAt = DateTime.now();
    entry.timer = Timer(duration, () => dismiss(id));
    _timers[id] = entry;
  }

  void _cancelTimer(String id) {
    final entry = _timers.remove(id);
    entry?.timer?.cancel();
  }

  void pauseTimer(String id) {
    final entry = _timers[id];
    if (entry == null || entry.paused) return;
    entry.timer?.cancel();
    entry.timer = null;
    if (entry.startedAt != null) {
      final elapsed = DateTime.now().difference(entry.startedAt!);
      final next = entry.remaining - elapsed;
      entry.remaining = next > Duration.zero
          ? next
          : const Duration(milliseconds: 200);
    }
    entry.paused = true;
  }

  void resumeTimer(String id) {
    final entry = _timers[id];
    if (entry == null || !entry.paused) return;
    entry.paused = false;
    entry.startedAt = DateTime.now();
    entry.timer = Timer(entry.remaining, () => dismiss(id));
  }

  void dismiss(String id) {
    _cancelTimer(id);
    final before = _items.length;
    _items.removeWhere((item) => item.id == id);
    if (_items.length != before) {
      notifyListeners();
    }
  }

  void clear() {
    if (_items.isEmpty && _timers.isEmpty) return;
    for (final entry in _timers.values) {
      entry.timer?.cancel();
    }
    _timers.clear();
    _items.clear();
    notifyListeners();
  }

  @override
  void dispose() {
    for (final entry in _timers.values) {
      entry.timer?.cancel();
    }
    _timers.clear();
    _items.clear();
    super.dispose();
  }
}

class AppToastScope extends InheritedNotifier<AppToastController> {
  const AppToastScope({
    super.key,
    required AppToastController controller,
    required super.child,
  }) : super(notifier: controller);

  static AppToastController? maybeOf(BuildContext context) {
    return context
        .dependOnInheritedWidgetOfExactType<AppToastScope>()
        ?.notifier;
  }

  static AppToastController? readOf(BuildContext context) {
    final element = context
        .getElementForInheritedWidgetOfExactType<AppToastScope>();
    final widget = element?.widget;
    return widget is AppToastScope ? widget.notifier : null;
  }
}

class AppToast {
  AppToast._();

  static void show(
    BuildContext context, {
    required String message,
    String? title,
    AppTone tone = AppTone.info,
    Duration? duration,
    String? actionLabel,
    VoidCallback? onAction,
    String? dedupeKey,
  }) {
    final controller = AppToastScope.readOf(context);
    if (controller == null || message.trim().isEmpty) return;
    controller.show(
      message: message,
      title: title,
      tone: tone,
      duration: duration,
      actionLabel: actionLabel,
      onAction: onAction,
      dedupeKey: dedupeKey,
    );
  }

  static void info(
    BuildContext context,
    String message, {
    String? title,
    Duration? duration,
    String? actionLabel,
    VoidCallback? onAction,
    String? dedupeKey,
  }) => show(
    context,
    message: message,
    title: title,
    tone: AppTone.info,
    duration: duration,
    actionLabel: actionLabel,
    onAction: onAction,
    dedupeKey: dedupeKey,
  );

  static void success(
    BuildContext context,
    String message, {
    String? title,
    Duration? duration,
    String? actionLabel,
    VoidCallback? onAction,
    String? dedupeKey,
  }) => show(
    context,
    message: message,
    title: title,
    tone: AppTone.success,
    duration: duration,
    actionLabel: actionLabel,
    onAction: onAction,
    dedupeKey: dedupeKey,
  );

  static void warning(
    BuildContext context,
    String message, {
    String? title,
    Duration? duration,
    String? actionLabel,
    VoidCallback? onAction,
    String? dedupeKey,
  }) => show(
    context,
    message: message,
    title: title,
    tone: AppTone.warning,
    duration: duration,
    actionLabel: actionLabel,
    onAction: onAction,
    dedupeKey: dedupeKey,
  );

  static void error(
    BuildContext context,
    String message, {
    String? title,
    Duration? duration,
    String? actionLabel,
    VoidCallback? onAction,
    String? dedupeKey,
  }) => show(
    context,
    message: message,
    title: title,
    tone: AppTone.destructive,
    duration: duration,
    actionLabel: actionLabel,
    onAction: onAction,
    dedupeKey: dedupeKey,
  );
}

class AppToastHost extends StatefulWidget {
  const AppToastHost({
    super.key,
    required this.controller,
    required this.child,
  });

  final AppToastController controller;
  final Widget child;

  @override
  State<AppToastHost> createState() => _AppToastHostState();
}

class _AppToastHostState extends State<AppToastHost> {
  late final OverlayEntry _toastEntry;

  @override
  void initState() {
    super.initState();
    _toastEntry = OverlayEntry(
      builder: (_) => Align(
        alignment: Alignment.bottomRight,
        child: Padding(
          padding: const EdgeInsets.all(16),
          child: ListenableBuilder(
            listenable: widget.controller,
            builder: (context, _) {
              final items = widget.controller.items;
              if (items.isEmpty) return const SizedBox.shrink();
              return ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 380),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.end,
                  children: [
                    for (var i = 0; i < items.length; i++) ...[
                      if (i > 0) const SizedBox(height: 8),
                      _ToastCard(
                        key: ValueKey(items[i].id),
                        item: items[i],
                        controller: widget.controller,
                      ),
                    ],
                  ],
                ),
              );
            },
          ),
        ),
      ),
    );
  }

  @override
  void didUpdateWidget(covariant AppToastHost oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.controller != widget.controller) {
      _toastEntry.markNeedsBuild();
    }
  }

  @override
  void dispose() {
    _toastEntry.remove();
    _toastEntry.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AppToastScope(
      controller: widget.controller,
      child: Stack(
        fit: StackFit.expand,
        children: [
          widget.child,
          Positioned.fill(
            child: Overlay(initialEntries: [_toastEntry]),
          ),
        ],
      ),
    );
  }
}

class _ToastCard extends StatelessWidget {
  const _ToastCard({super.key, required this.item, required this.controller});

  final AppToastItem item;
  final AppToastController controller;

  IconData _iconFor(AppTone tone) {
    return switch (tone) {
      AppTone.success => Icons.check_circle_outline,
      AppTone.warning => Icons.warning_amber_rounded,
      AppTone.destructive => Icons.error_outline,
      AppTone.primary => Icons.bolt_outlined,
      AppTone.info || AppTone.neutral => Icons.info_outline,
    };
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final (accent, _) = colors.toneColors(item.tone);
    final hasAction = item.actionLabel != null && item.onAction != null;

    return MouseRegion(
      onEnter: (_) => controller.pauseTimer(item.id),
      onExit: (_) => controller.resumeTimer(item.id),
      child: Material(
        color: Colors.transparent,
        child: Container(
          constraints: const BoxConstraints(minWidth: 260, maxWidth: 380),
          decoration: BoxDecoration(
            color: colors.surfaceElevated,
            borderRadius: AppRadii.radiusLg,
            border: Border.all(color: colors.border),
            boxShadow: [
              BoxShadow(
                color: Colors.black.withValues(alpha: 0.28),
                blurRadius: 16,
                offset: const Offset(0, 6),
              ),
            ],
          ),
          clipBehavior: Clip.antiAlias,
          child: IntrinsicHeight(
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Container(width: 3, color: accent),
                Expanded(
                  child: Padding(
                    padding: const EdgeInsets.fromLTRB(12, 10, 8, 10),
                    child: Column(
                      mainAxisSize: MainAxisSize.min,
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Row(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Padding(
                              padding: const EdgeInsets.only(top: 1),
                              child: Icon(
                                _iconFor(item.tone),
                                size: 16,
                                color: accent,
                              ),
                            ),
                            const SizedBox(width: 8),
                            Expanded(
                              child: Column(
                                mainAxisSize: MainAxisSize.min,
                                crossAxisAlignment: CrossAxisAlignment.start,
                                children: [
                                  if (item.title != null &&
                                      item.title!.trim().isNotEmpty) ...[
                                    Text(
                                      item.title!,
                                      maxLines: 1,
                                      overflow: TextOverflow.ellipsis,
                                      style: TextStyle(
                                        fontSize: 13.5,
                                        fontWeight: FontWeight.w600,
                                        color: colors.foregroundStrong,
                                        height: 1.3,
                                      ),
                                    ),
                                    const SizedBox(height: 2),
                                  ],
                                  Text(
                                    item.message,
                                    maxLines: 4,
                                    overflow: TextOverflow.ellipsis,
                                    style: TextStyle(
                                      fontSize: 13.0,
                                      color: colors.foreground,
                                      height: 1.4,
                                    ),
                                  ),
                                ],
                              ),
                            ),
                            const SizedBox(width: 4),
                            Semantics(
                              label: 'Dismiss notification',
                              button: true,
                              child: IconButton(
                                tooltip: 'Dismiss',
                                onPressed: () => controller.dismiss(item.id),
                                icon: Icon(
                                  Icons.close,
                                  size: 14,
                                  color: colors.mutedForeground,
                                ),
                                constraints: const BoxConstraints.tightFor(
                                  width: 24,
                                  height: 24,
                                ),
                                padding: EdgeInsets.zero,
                              ),
                            ),
                          ],
                        ),
                        if (hasAction) ...[
                          const SizedBox(height: 8),
                          Padding(
                            padding: const EdgeInsets.only(left: 24),
                            child: OutlinedButton(
                              style: item.tone == AppTone.warning
                                  ? AppButtonStyles.compactFilled(context)
                                  : AppButtonStyles.compactOutlined(context),
                              onPressed: () {
                                final cb = item.onAction!;
                                controller.dismiss(item.id);
                                cb();
                              },
                              child: Text(item.actionLabel!),
                            ),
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
