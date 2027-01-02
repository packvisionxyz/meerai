import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/app_banner.dart';
import '../../../ui/widgets/app_toast.dart';
import '../../../ui/widgets/confirm_dialog.dart';
import '../../../ui/widgets/drag_auto_scroller.dart';
import '../../../ui/widgets/popup_menu.dart';
import '../../../ui/widgets/search_field.dart';
import '../../../ui/widgets/select.dart';
import '../../../ui/widgets/status_badge.dart';
import '../../../ui/widgets/tap_surface.dart';
import '../../../utils/coalesced_refresh.dart';
import 'studio_board_widgets.dart';

enum StudioBoardSortMode {
  manual('Board order'),
  recentlyChanged('Recently changed'),
  newest('Newest first'),
  oldest('Oldest first'),
  priority('Priority');

  const StudioBoardSortMode(this.label);
  final String label;
}

enum _BoardCreateAction { ticket, epic, initiative }

class _DraggedSubtask {
  const _DraggedSubtask({required this.sourceCrId, required this.subtask});

  final String sourceCrId;
  final StudioCrSubtaskInfo subtask;
}

class _BoardCardShell extends StatefulWidget {
  const _BoardCardShell({
    required this.borderColor,
    required this.backgroundColor,
    required this.accentColor,
    required this.borderWidth,
    required this.onTap,
    required this.builder,
  });

  final Color borderColor;
  final Color backgroundColor;
  final Color? accentColor;
  final double borderWidth;
  final VoidCallback? onTap;
  final Widget Function(BuildContext context, bool hovered) builder;

  @override
  State<_BoardCardShell> createState() => _BoardCardShellState();
}

class _BoardCardShellState extends State<_BoardCardShell> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final effectiveBorder = _hovered && widget.borderWidth == 1
        ? colors.border.withValues(alpha: 0.9)
        : widget.borderColor;
    return MouseRegion(
      onEnter: (_) {
        if (mounted) setState(() => _hovered = true);
      },
      onExit: (_) {
        if (mounted) setState(() => _hovered = false);
      },
      child: TapSurface(
        borderRadius: AppRadii.radiusMd,
        color: widget.backgroundColor,
        onTap: widget.onTap,
        child: AnimatedContainer(
          duration: const Duration(milliseconds: 120),
          curve: Curves.easeOut,
          decoration: BoxDecoration(
            borderRadius: AppRadii.radiusMd,
            border: Border.all(
              color: effectiveBorder,
              width: widget.borderWidth,
            ),
          ),
          child: ClipRRect(
            borderRadius: AppRadii.radiusMd,
            child: Stack(
              children: [
                Padding(
                  padding: EdgeInsets.fromLTRB(
                    widget.accentColor != null ? 12.5 : 12,
                    11,
                    11,
                    11,
                  ),
                  child: widget.builder(context, _hovered),
                ),
                if (widget.accentColor != null)
                  Positioned(
                    left: 0,
                    top: 0,
                    bottom: 0,
                    width: 2.5,
                    child: ColoredBox(color: widget.accentColor!),
                  ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _KanbanColumnHeader extends StatefulWidget {
  const _KanbanColumnHeader({
    required this.col,
    required this.dotColor,
    required this.count,
    required this.showAiTodo,
    required this.showBacklogSchedule,
    required this.canManage,
    required this.onOrchestrateTodo,
    required this.onScheduleBacklog,
    required this.onRename,
    required this.onDelete,
  });

  final StudioBoardColumnInfo col;
  final Color dotColor;
  final int count;
  final bool showAiTodo;
  final bool showBacklogSchedule;
  final bool canManage;
  final VoidCallback onOrchestrateTodo;
  final ValueChanged<String> onScheduleBacklog;
  final VoidCallback onRename;
  final VoidCallback? onDelete;

  @override
  State<_KanbanColumnHeader> createState() => _KanbanColumnHeaderState();
}

class _KanbanColumnHeaderState extends State<_KanbanColumnHeader> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return MouseRegion(
      onEnter: (_) {
        if (mounted) setState(() => _hovered = true);
      },
      onExit: (_) {
        if (mounted) setState(() => _hovered = false);
      },
      child: Padding(
        padding: const EdgeInsets.fromLTRB(4, 2, 2, 8),
        child: Row(
          children: [
            Container(
              width: 8,
              height: 8,
              decoration: BoxDecoration(
                color: widget.dotColor,
                shape: BoxShape.circle,
              ),
            ),
            const SizedBox(width: 7),
            Expanded(
              child: Text(
                widget.col.label,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                  fontSize: 13.5,
                  fontWeight: FontWeight.w600,
                  letterSpacing: 0.1,
                  color: colors.foregroundStrong,
                ),
              ),
            ),
            Container(
              key: Key('studio-board-col-count-${widget.col.id}'),
              padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 1.5),
              decoration: BoxDecoration(
                color: colors.secondary,
                borderRadius: AppRadii.radiusFull,
              ),
              child: Text(
                '${widget.count}',
                style: AppTypography.monoStyle(
                  12.0,
                  color: colors.mutedForeground,
                ),
              ),
            ),
            if (widget.canManage) ...[
              if (widget.showAiTodo) ...[
                const SizedBox(width: 2),
                TapSurface(
                  key: const Key('studio-todo-orchestrate-btn'),
                  tooltip: 'Orchestrate To Do (Director)',
                  semanticLabel: 'Orchestrate To Do',
                  borderRadius: AppRadii.radiusXs,
                  onTap: widget.onOrchestrateTodo,
                  child: Padding(
                    padding: const EdgeInsets.all(3),
                    child: Icon(
                      Icons.auto_awesome,
                      size: 14.5,
                      color: colors.info,
                    ),
                  ),
                ),
              ],
              if (widget.showBacklogSchedule) ...[
                const SizedBox(width: 2),
                PopupMenu<String>(
                  key: const Key('studio-backlog-schedule-all'),
                  tooltip: 'Schedule all backlog tickets',
                  borderRadius: AppRadii.radiusXs,
                  onSelected: widget.onScheduleBacklog,
                  items: const [
                    MenuItem(
                      value: 'auto',
                      label: 'Run all (Director auto)',
                    ),
                    MenuItem(value: 'queue', label: 'Queue all in To Do'),
                  ],
                  child: Padding(
                    padding: const EdgeInsets.all(3),
                    child: Icon(
                      Icons.playlist_play,
                      size: 15.5,
                      color: colors.info,
                    ),
                  ),
                ),
              ],
              AnimatedOpacity(
                duration: const Duration(milliseconds: 120),
                curve: Curves.easeOut,
                opacity: _hovered ? 1.0 : 0.0,
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    const SizedBox(width: 2),
                    TapSurface(
                      key: Key('studio-board-col-rename-${widget.col.id}'),
                      tooltip: 'Rename column',
                      semanticLabel: 'Rename ${widget.col.label}',
                      borderRadius: AppRadii.radiusXs,
                      onTap: widget.onRename,
                      child: Padding(
                        padding: const EdgeInsets.all(3),
                        child: Icon(
                          Icons.edit_outlined,
                          size: 13,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ),
                    if (widget.onDelete != null)
                      TapSurface(
                        key: Key('studio-board-col-delete-${widget.col.id}'),
                        tooltip: 'Delete column',
                        semanticLabel: 'Delete ${widget.col.label}',
                        borderRadius: AppRadii.radiusXs,
                        onTap: widget.onDelete,
                        child: Padding(
                          padding: const EdgeInsets.all(3),
                          child: Icon(
                            Icons.delete_outline,
                            size: 13,
                            color: colors.mutedForeground,
                          ),
                        ),
                      ),
                  ],
                ),
              ),
            ],
          ],
        ),
      ),
    );
  }
}

class _BoardSubtaskRowShell extends StatefulWidget {
  const _BoardSubtaskRowShell({
    required this.rowKey,
    required this.interactive,
    required this.isEditing,
    required this.isFailed,
    required this.onOpen,
    required this.builder,
  });

  final Key rowKey;
  final bool interactive;
  final bool isEditing;
  final bool isFailed;
  final VoidCallback? onOpen;
  final Widget Function(BuildContext context, bool hovered) builder;

  @override
  State<_BoardSubtaskRowShell> createState() => _BoardSubtaskRowShellState();
}

class _BoardSubtaskRowShellState extends State<_BoardSubtaskRowShell> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final bg = widget.isFailed
        ? colors.tintFill(colors.destructive).withValues(alpha: 0.45)
        : (_hovered && !widget.isEditing
              ? colors.hoverSurface
              : Colors.transparent);
    return MouseRegion(
      onEnter: (_) {
        if (mounted) setState(() => _hovered = true);
      },
      onExit: (_) {
        if (mounted) setState(() => _hovered = false);
      },
      child: TapSurface(
        key: widget.rowKey,
        borderRadius: AppRadii.radiusSm,
        color: bg,
        onTap: widget.isEditing ? null : widget.onOpen,
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 5),
          child: widget.builder(context, _hovered),
        ),
      ),
    );
  }
}

class StudioBoardView extends StatefulWidget {
  const StudioBoardView({
    super.key,
    required this.client,
    required this.projectId,
    this.projectRepos = const [],
    this.refreshRevision = 0,
    this.detailRefreshRevision = 0,
    this.runsRevision = 0,
    this.workersRevision = 0,
    this.onRequestAiEdit,
  });

  final StudioApiClient? client;
  final String projectId;
  final List<StudioProjectRepoInfo> projectRepos;
  final int refreshRevision;
  final int detailRefreshRevision;
  final int runsRevision;
  final int workersRevision;
  final void Function(String prompt, {String? roleId, String? contextLabel})?
  onRequestAiEdit;

  @override
  State<StudioBoardView> createState() => _StudioBoardViewState();
}

class _StudioBoardViewState extends State<StudioBoardView> {
  static const double _minZoom = 0.5;
  static const double _maxZoom = 1.5;
  static const double _zoomStep = 0.1;

  List<StudioBoardColumnInfo> _columns = StudioBoardColumnInfo.defaultColumns;
  List<StudioInitiativeInfo> _initiatives = const [];
  List<StudioEpicInfo> _epics = const [];
  List<StudioChangeRequestInfo> _changeRequests = const [];
  List<StudioWorkerInfo> _workers = const [];
  String? _selectedInitiativeId;
  String? _selectedEpicId;
  String _searchQuery = '';
  String? _priorityFilter;
  String? _assigneeFilter;
  String? _repoFilter;
  StudioBoardSortMode _sortMode = StudioBoardSortMode.manual;
  bool _showFilters = false;
  bool _loading = false;
  final CoalescedRefresh _boardRefresh = CoalescedRefresh();
  final Set<String> _startingCrIds = <String>{};
  final Set<String> _expandedCardIds = <String>{};
  String? _quickAddColumnId;
  String _quickAddPriority = 'medium';
  final TextEditingController _quickAddCtrl = TextEditingController();
  bool _addingColumn = false;
  final TextEditingController _newColumnCtrl = TextEditingController();
  String? _addingSubtaskCrId;
  final TextEditingController _addSubtaskCtrl = TextEditingController();
  String? _editingSubtaskId;
  final TextEditingController _editSubtaskCtrl = TextEditingController();
  final TextEditingController _searchCtrl = TextEditingController();
  final ScrollController _boardHorizontalCtrl = ScrollController();
  final ScrollController _boardVerticalCtrl = ScrollController();
  final DragAutoScrollController _dragAutoScroll = DragAutoScrollController();
  String? _draggingCrId;
  String? _draggingSubtaskId;
  String? _error;
  final ValueNotifier<int> _detailRefreshNotifier = ValueNotifier<int>(0);
  double _zoom = 1.0;
  bool _spacePressed = false;
  bool _handMode = false;
  bool _panning = false;
  Offset? _lastPanPosition;

  bool get _isPanModeActive => _spacePressed || _handMode || _panning;

  @override
  void initState() {
    super.initState();
    HardwareKeyboard.instance.addHandler(_handleHardwareKey);
    unawaited(_load());
  }

  @override
  void dispose() {
    HardwareKeyboard.instance.removeHandler(_handleHardwareKey);
    _boardHorizontalCtrl.dispose();
    _boardVerticalCtrl.dispose();
    _quickAddCtrl.dispose();
    _newColumnCtrl.dispose();
    _addSubtaskCtrl.dispose();
    _editSubtaskCtrl.dispose();
    _searchCtrl.dispose();
    _detailRefreshNotifier.dispose();
    super.dispose();
  }

  bool _isTextInputFocused() {
    final focusContext = FocusManager.instance.primaryFocus?.context;
    if (focusContext == null || !focusContext.mounted) return false;
    if (focusContext.widget is EditableText) return true;
    return focusContext.findAncestorWidgetOfExactType<EditableText>() != null;
  }

  bool _isBoardRouteCurrent() {
    if (!mounted) return false;
    return ModalRoute.of(context)?.isCurrent ?? true;
  }

  bool _handleHardwareKey(KeyEvent event) {
    if (!mounted) return false;
    final key = event.logicalKey;
    if (key == LogicalKeyboardKey.space) {
      if (_draggingCrId != null || _draggingSubtaskId != null) return false;
      if (event is KeyDownEvent) {
        if (_isTextInputFocused() || !_isBoardRouteCurrent()) return false;
        if (!_spacePressed) {
          setState(() => _spacePressed = true);
        }
        return true;
      }
      if (event is KeyRepeatEvent) {
        return _spacePressed;
      }
      if (event is KeyUpEvent) {
        if (_spacePressed || _panning) {
          setState(() {
            _spacePressed = false;
            if (!_handMode) {
              _panning = false;
              _lastPanPosition = null;
            }
          });
          return true;
        }
        return false;
      }
      return false;
    }

    if (event is! KeyDownEvent) return false;
    if (_isTextInputFocused() || !_isBoardRouteCurrent()) return false;

    if (key == LogicalKeyboardKey.escape) {
      if (_handMode || _spacePressed || _panning) {
        setState(() {
          _handMode = false;
          _spacePressed = false;
          _panning = false;
          _lastPanPosition = null;
        });
        return true;
      }
      return false;
    }

    final ctrlOrMeta =
        HardwareKeyboard.instance.isControlPressed ||
        HardwareKeyboard.instance.isMetaPressed;
    final alt = HardwareKeyboard.instance.isAltPressed;

    if (key == LogicalKeyboardKey.keyH && !ctrlOrMeta && !alt) {
      setState(() {
        _handMode = !_handMode;
        if (!_handMode) {
          _panning = false;
          _lastPanPosition = null;
        }
      });
      return true;
    }

    if (ctrlOrMeta) {
      if (key == LogicalKeyboardKey.equal ||
          key == LogicalKeyboardKey.add ||
          key == LogicalKeyboardKey.numpadAdd) {
        _setZoom(_zoom + _zoomStep);
        return true;
      }
      if (key == LogicalKeyboardKey.minus ||
          key == LogicalKeyboardKey.numpadSubtract) {
        _setZoom(_zoom - _zoomStep);
        return true;
      }
      if (key == LogicalKeyboardKey.digit0 ||
          key == LogicalKeyboardKey.numpad0) {
        _setZoom(1.0);
        return true;
      }
    }
    return false;
  }

  void _panBy(Offset delta) {
    if (_boardHorizontalCtrl.hasClients) {
      final pos = _boardHorizontalCtrl.position;
      _boardHorizontalCtrl.jumpTo(
        (_boardHorizontalCtrl.offset - delta.dx).clamp(
          0.0,
          pos.maxScrollExtent,
        ),
      );
    }
    if (_boardVerticalCtrl.hasClients) {
      final pos = _boardVerticalCtrl.position;
      _boardVerticalCtrl.jumpTo(
        (_boardVerticalCtrl.offset - delta.dy).clamp(0.0, pos.maxScrollExtent),
      );
    }
  }

  void _scrollBy(double dx, double dy) {
    if (dx != 0 && _boardHorizontalCtrl.hasClients) {
      final pos = _boardHorizontalCtrl.position;
      _boardHorizontalCtrl.jumpTo(
        (_boardHorizontalCtrl.offset + dx).clamp(0.0, pos.maxScrollExtent),
      );
    }
    if (dy != 0 && _boardVerticalCtrl.hasClients) {
      final pos = _boardVerticalCtrl.position;
      _boardVerticalCtrl.jumpTo(
        (_boardVerticalCtrl.offset + dy).clamp(0.0, pos.maxScrollExtent),
      );
    }
  }

  void _setZoom(double targetZoom, {Offset? focalPoint}) {
    final next = ((targetZoom * 100).round() / 100.0).clamp(_minZoom, _maxZoom);
    if ((next - _zoom).abs() < 0.001) return;
    final oldZoom = _zoom;
    final oldX = _boardHorizontalCtrl.hasClients
        ? _boardHorizontalCtrl.offset
        : 0.0;
    final oldY = _boardVerticalCtrl.hasClients
        ? _boardVerticalCtrl.offset
        : 0.0;
    setState(() => _zoom = next);
    if (focalPoint != null) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (!mounted) return;
        if (_boardHorizontalCtrl.hasClients) {
          final targetX =
              ((oldX + focalPoint.dx) / oldZoom) * next - focalPoint.dx;
          _boardHorizontalCtrl.jumpTo(
            targetX.clamp(0.0, _boardHorizontalCtrl.position.maxScrollExtent),
          );
        }
        if (_boardVerticalCtrl.hasClients) {
          final targetY =
              ((oldY + focalPoint.dy) / oldZoom) * next - focalPoint.dy;
          _boardVerticalCtrl.jumpTo(
            targetY.clamp(0.0, _boardVerticalCtrl.position.maxScrollExtent),
          );
        }
      });
    }
  }

  void _handlePointerSignal(PointerSignalEvent event) {
    if (event is PointerScaleEvent) {
      GestureBinding.instance.pointerSignalResolver.register(event, (_) {
        _setZoom(_zoom * event.scale, focalPoint: event.localPosition);
      });
      return;
    }
    if (event is PointerScrollEvent) {
      final ctrlOrMeta =
          HardwareKeyboard.instance.isControlPressed ||
          HardwareKeyboard.instance.isMetaPressed;
      final shift = HardwareKeyboard.instance.isShiftPressed;
      if (ctrlOrMeta) {
        GestureBinding.instance.pointerSignalResolver.register(event, (_) {
          _setZoom(
            _zoom * math.exp(-event.scrollDelta.dy * 0.002),
            focalPoint: event.localPosition,
          );
        });
      } else if (shift) {
        GestureBinding.instance.pointerSignalResolver.register(event, (_) {
          _scrollBy(event.scrollDelta.dy + event.scrollDelta.dx, 0);
        });
      } else {
        GestureBinding.instance.pointerSignalResolver.register(event, (_) {
          _scrollBy(event.scrollDelta.dx, event.scrollDelta.dy);
        });
      }
    }
  }

  void _onMiddlePointerDown(PointerDownEvent event) {
    if ((event.buttons & kMiddleMouseButton) != 0) {
      setState(() {
        _panning = true;
        _lastPanPosition = event.position;
      });
    }
  }

  void _onOverlayPointerDown(PointerDownEvent event) {
    if ((event.buttons & (kPrimaryButton | kMiddleMouseButton)) != 0) {
      setState(() {
        _panning = true;
        _lastPanPosition = event.position;
      });
    }
  }

  void _onPanPointerMove(PointerMoveEvent event) {
    if (!_panning || _lastPanPosition == null) return;
    final delta = event.position - _lastPanPosition!;
    _lastPanPosition = event.position;
    _panBy(delta);
  }

  void _onPanPointerEnd(PointerEvent _) {
    if (!_panning) return;
    final spaceStillDown = HardwareKeyboard.instance.isLogicalKeyPressed(
      LogicalKeyboardKey.space,
    );
    setState(() {
      _panning = false;
      _lastPanPosition = null;
      if (!spaceStillDown && _spacePressed) {
        _spacePressed = false;
      }
    });
  }

  void _setNotice(String? message) {
    if (!mounted || message == null || message.trim().isEmpty) return;
    AppToast.info(context, message);
  }

  @override
  void didUpdateWidget(covariant StudioBoardView oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.projectId != widget.projectId) {
      _selectedInitiativeId = null;
      _selectedEpicId = null;
      _columns = StudioBoardColumnInfo.defaultColumns;
      _expandedCardIds.clear();
      unawaited(_load());
    } else if (oldWidget.refreshRevision != widget.refreshRevision ||
        oldWidget.workersRevision != widget.workersRevision ||
        !identical(oldWidget.client, widget.client)) {
      _detailRefreshNotifier.value++;
      unawaited(_load(silent: true));
    } else if (oldWidget.detailRefreshRevision !=
            widget.detailRefreshRevision ||
        oldWidget.runsRevision != widget.runsRevision) {
      _detailRefreshNotifier.value++;
    }
  }

  Future<void> _load({bool silent = false}) {
    if (widget.client == null) return Future<void>.value();
    var currentSilent = silent;
    return _boardRefresh.trigger(
      () async {
        final client = widget.client;
        if (client == null || !mounted) return;
        final isSilent = currentSilent;
        currentSilent = true;
        final showSpinner =
            !isSilent || (_initiatives.isEmpty && _changeRequests.isEmpty);
        if (showSpinner) {
          setState(() {
            _loading = true;
            _error = null;
          });
        }
        final requestedProjectId = widget.projectId;
        final requestedInitiativeId = _selectedInitiativeId;
        final requestedEpicId = _selectedEpicId;
        try {
          final metaResults = await Future.wait<Object>([
            client
                .listBoardColumns(requestedProjectId)
                .then(
                  (c) =>
                      c.isNotEmpty ? c : StudioBoardColumnInfo.defaultColumns,
                )
                .catchError((Object _) => StudioBoardColumnInfo.defaultColumns),
            client.listInitiatives(requestedProjectId),
            client
                .listEpics(requestedProjectId)
                .catchError((Object _) => const <StudioEpicInfo>[]),
            client
                .listWorkers(requestedProjectId)
                .catchError((Object _) => const <StudioWorkerInfo>[]),
          ]);
          final columns = metaResults[0] as List<StudioBoardColumnInfo>;
          final initiatives = metaResults[1] as List<StudioInitiativeInfo>;
          final epics = metaResults[2] as List<StudioEpicInfo>;
          final workers = metaResults[3] as List<StudioWorkerInfo>;
          final effectiveInitiativeId =
              requestedInitiativeId != null &&
                  initiatives.any((m) => m.id == requestedInitiativeId)
              ? requestedInitiativeId
              : null;
          final effectiveEpicId =
              requestedEpicId != null &&
                  epics.any((e) => e.id == requestedEpicId)
              ? requestedEpicId
              : null;
          final crs = await client.listChangeRequests(
            requestedProjectId,
            initiativeId: effectiveInitiativeId,
            epicId: effectiveEpicId,
          );
          if (!mounted || widget.projectId != requestedProjectId) return;
          setState(() {
            _columns = columns;
            _initiatives = initiatives;
            _epics = epics;
            _workers = workers;
            _selectedInitiativeId = effectiveInitiativeId;
            _selectedEpicId = effectiveEpicId;
            _changeRequests = crs;
            _loading = false;
            _error = null;
          });
        } catch (err) {
          if (!mounted || widget.projectId != requestedProjectId) return;
          setState(() {
            _error = err.toString();
            _loading = false;
          });
        }
      },
      shouldContinue: () => mounted,
    );
  }

  List<({String id, String label})> get _availableAgents {
    final byId = <String, String>{};
    for (final w in _workers) {
      final id = w.roleId.trim();
      if (id.isNotEmpty) {
        byId[id] = w.label.trim().isNotEmpty ? w.label.trim() : id;
      }
    }
    for (final cr in _changeRequests) {
      final a = cr.assignee?.trim();
      if (a != null && a.isNotEmpty) {
        byId.putIfAbsent(a, () => a);
      }
      for (final st in cr.subtasks) {
        final r = st.roleId.trim();
        if (r.isNotEmpty) {
          byId.putIfAbsent(r, () => r);
        }
      }
    }
    byId.putIfAbsent('director', () => 'Director');
    byId.putIfAbsent('product-manager', () => 'Product Manager');
    final entries = byId.entries
        .map((e) => (id: e.key, label: e.value))
        .toList(growable: false);
    entries.sort(
      (a, b) => a.label.toLowerCase().compareTo(b.label.toLowerCase()),
    );
    return entries;
  }

  Map<String, String> get _issueKeyMap {
    final map = <String, String>{};
    for (var i = 0; i < _changeRequests.length; i++) {
      final cr = _changeRequests[i];
      map[cr.id] = displayIssueKey(cr, i);
    }
    return map;
  }

  String? _epicTitleFor(String? epicId) {
    if (epicId == null || epicId.isEmpty) return null;
    for (final epic in _epics) {
      if (epic.id == epicId) return epic.title;
    }
    return null;
  }

  bool _matchesFilters(StudioChangeRequestInfo cr, String issueKey) {
    final q = _searchQuery.trim().toLowerCase();
    if (q.isNotEmpty) {
      final inTitle = cr.title.toLowerCase().contains(q);
      final inKey = issueKey.toLowerCase().contains(q);
      final epicTitle = _epicTitleFor(cr.epicId);
      final inEpic = epicTitle?.toLowerCase().contains(q) ?? false;
      final inSubtasks = cr.subtasks.any(
        (s) => s.title.toLowerCase().contains(q),
      );
      if (!inTitle && !inKey && !inEpic && !inSubtasks) return false;
    }
    if (_priorityFilter != null && _priorityFilter!.isNotEmpty) {
      if (StudioIssuePriorityOption.fromId(cr.priority).id != _priorityFilter) {
        return false;
      }
    }
    if (_assigneeFilter != null && _assigneeFilter!.isNotEmpty) {
      final a = cr.assignee?.trim() ?? '';
      if (_assigneeFilter == '__unassigned__') {
        if (a.isNotEmpty) return false;
      } else if (a != _assigneeFilter) {
        return false;
      }
    }
    if (_repoFilter != null && _repoFilter!.isNotEmpty) {
      final effectiveRepo =
          (cr.repoAlias == null || cr.repoAlias!.trim().isEmpty)
          ? 'primary'
          : cr.repoAlias!.trim();
      if (effectiveRepo != _repoFilter) return false;
    }
    return true;
  }

  int _lastChangeMs(StudioChangeRequestInfo cr) {
    var latest = math.max(cr.updatedAtMs, cr.createdAtMs);
    for (final st in cr.subtasks) {
      latest = math.max(
        latest,
        math.max(st.completedAtMs ?? 0, st.createdAtMs),
      );
    }
    for (final c in cr.commits) {
      latest = math.max(latest, c.committedAtMs);
    }
    return latest;
  }

  int _completedAtMs(StudioChangeRequestInfo cr) {
    if (cr.completedAtMs != null && cr.completedAtMs! > 0) {
      return cr.completedAtMs!;
    }
    return _lastChangeMs(cr);
  }

  List<StudioChangeRequestInfo> _sortColumnItems(
    List<StudioChangeRequestInfo> items, {
    required String colId,
  }) {
    if (colId == 'done') {
      final sorted = List<StudioChangeRequestInfo>.of(items);
      sorted.sort((a, b) {
        final cmp = _completedAtMs(b).compareTo(_completedAtMs(a));
        if (cmp != 0) return cmp;
        final updated = b.updatedAtMs.compareTo(a.updatedAtMs);
        if (updated != 0) return updated;
        final created = b.createdAtMs.compareTo(a.createdAtMs);
        if (created != 0) return created;
        return a.id.compareTo(b.id);
      });
      return sorted;
    }
    if (_sortMode == StudioBoardSortMode.manual) return items;
    final sorted = List<StudioChangeRequestInfo>.of(items);
    sorted.sort((a, b) {
      final cmp = switch (_sortMode) {
        StudioBoardSortMode.manual => 0,
        StudioBoardSortMode.recentlyChanged => _lastChangeMs(
          b,
        ).compareTo(_lastChangeMs(a)),
        StudioBoardSortMode.newest => b.createdAtMs.compareTo(a.createdAtMs),
        StudioBoardSortMode.oldest => a.createdAtMs.compareTo(b.createdAtMs),
        StudioBoardSortMode.priority => StudioIssuePriorityOption.fromId(
          b.priority,
        ).index.compareTo(StudioIssuePriorityOption.fromId(a.priority).index),
      };
      if (cmp != 0) return cmp;
      final tie = switch (_sortMode) {
        StudioBoardSortMode.oldest => _lastChangeMs(
          a,
        ).compareTo(_lastChangeMs(b)),
        StudioBoardSortMode.recentlyChanged => b.createdAtMs.compareTo(
          a.createdAtMs,
        ),
        _ => _lastChangeMs(b).compareTo(_lastChangeMs(a)),
      };
      if (tie != 0) return tie;
      return a.id.compareTo(b.id);
    });
    return sorted;
  }

  String _columnIdForCr(StudioChangeRequestInfo cr) {
    if (_startingCrIds.contains(cr.id)) return 'todo';
    if (cr.columnId != null &&
        cr.columnId!.isNotEmpty &&
        _columns.any((c) => c.id == cr.columnId)) {
      return cr.columnId!;
    }
    return switch (cr.status) {
      'queued' => 'todo',
      'in_progress' || 'paused' || 'changes_requested' => 'in_progress',
      'in_review' => 'in_review',
      'applied' || 'cancelled' => 'done',
      _ => 'backlog',
    };
  }

  Color _dotColorForColumn(AppColors colors, String colId) => switch (colId) {
    'backlog' => colors.mutedForeground,
    'todo' => colors.info,
    'in_progress' => colors.warning,
    'in_review' => colors.primary,
    'done' => colors.success,
    _ => colors.info,
  };

  String _emptyHintForColumn(String colId) => switch (colId) {
    'backlog' => 'No backlog items yet',
    'todo' => 'Drop a task here to auto-start',
    _ => 'Drop a task here',
  };

  Future<void> _newInitiativeDialog() async {
    final client = widget.client;
    if (client == null) return;
    final created = await showDialog<bool>(
      context: context,
      builder: (_) =>
          CreateInitiativeDialog(client: client, projectId: widget.projectId),
    );
    if (created == true && mounted) {
      await _load();
    }
  }

  Future<void> _newEpicDialog() async {
    final client = widget.client;
    if (client == null) return;
    final created = await showDialog<bool>(
      context: context,
      builder: (_) => CreateEpicDialog(
        client: client,
        projectId: widget.projectId,
        initiatives: _initiatives,
        initialInitiativeId: _selectedInitiativeId,
      ),
    );
    if (created == true && mounted) {
      await _load();
    }
  }

  Future<void> _editEpicDialog(StudioEpicInfo epic) async {
    final client = widget.client;
    if (client == null) return;
    final updated = await showDialog<bool>(
      context: context,
      builder: (_) => EditEpicDialog(
        client: client,
        projectId: widget.projectId,
        epic: epic,
        initiatives: _initiatives,
      ),
    );
    if (updated == true && mounted) {
      await _load();
    }
  }

  Future<void> _newCrDialog({String? initialColumnId}) async {
    final client = widget.client;
    if (client == null) return;
    final created = await showDialog<bool>(
      context: context,
      builder: (_) => CreateCrDialog(
        client: client,
        projectId: widget.projectId,
        initiatives: _initiatives,
        epics: _epics,
        initialInitiativeId: _selectedInitiativeId,
        initialEpicId: _selectedEpicId,
        initialColumnId: initialColumnId,
        availableAgents: _availableAgents,
        projectRepos: widget.projectRepos,
        initialRepoAlias: _repoFilter,
      ),
    );
    if (created == true && mounted) {
      await _load();
    }
  }

  Future<void> _submitQuickAdd(StudioBoardColumnInfo col) async {
    final client = widget.client;
    final title = _quickAddCtrl.text.trim();
    if (client == null || title.isEmpty) return;
    String? status;
    String? columnId;
    if (col.isBuiltIn) {
      status = switch (col.id) {
        'todo' => 'queued',
        'in_progress' => 'in_progress',
        'in_review' => 'in_review',
        'done' => 'applied',
        _ => 'planned',
      };
    } else {
      columnId = col.id;
    }
    setState(() {
      _error = null;
    });
    try {
      final created = await client.createChangeRequest(
        widget.projectId,
        title: title,
        initiativeId: _selectedInitiativeId,
        status: status,
        priority: _quickAddPriority,
        columnId: columnId,
      );
      if (!mounted) return;
      setState(() {
        _changeRequests = [..._changeRequests, created];
        _quickAddCtrl.clear();
        _quickAddColumnId = null;
        _quickAddPriority = 'medium';
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _createColumn() async {
    final client = widget.client;
    final label = _newColumnCtrl.text.trim();
    if (client == null || label.isEmpty) return;
    setState(() {
      _error = null;
    });
    try {
      final col = await client.createBoardColumn(
        widget.projectId,
        label: label,
      );
      if (!mounted) return;
      setState(() {
        _columns = [..._columns, col];
        _newColumnCtrl.clear();
        _addingColumn = false;
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _renameColumn(StudioBoardColumnInfo col) async {
    final client = widget.client;
    if (client == null) return;
    final nextLabel = await showDialog<String>(
      context: context,
      builder: (_) => RenameColumnDialog(initialLabel: col.label),
    );
    if (nextLabel == null ||
        nextLabel.trim().isEmpty ||
        nextLabel.trim() == col.label ||
        !mounted) {
      return;
    }
    try {
      final updated = await client.renameBoardColumn(
        widget.projectId,
        col.id,
        label: nextLabel.trim(),
      );
      if (!mounted) return;
      setState(() {
        _columns = _columns
            .map((c) => c.id == col.id ? updated : c)
            .toList(growable: false);
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _deleteColumn(StudioBoardColumnInfo col) async {
    final client = widget.client;
    if (client == null || col.isBuiltIn) return;
    final confirmed = await showConfirmDialog(
      context,
      title: 'Delete column "${col.label}"?',
      message:
          'Tasks in this column will return to their workflow status column.',
      confirmLabel: 'Delete',
      destructive: true,
    );
    if (!confirmed || !mounted) return;
    try {
      await client.deleteBoardColumn(widget.projectId, col.id);
      if (!mounted) return;
      setState(() {
        _columns = _columns
            .where((c) => c.id != col.id)
            .toList(growable: false);
        _changeRequests = _changeRequests
            .map(
              (cr) =>
                  cr.columnId == col.id ? cr.copyWith(clearColumnId: true) : cr,
            )
            .toList(growable: false);
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _executeCr(
    StudioChangeRequestInfo cr, {
    String? schedule,
  }) async {
    if (cr.isRequirementBlocked) {
      final openTitles = cr.openRequirementBlockers
          .map((b) => b.title)
          .join(', ');
      setState(
        () => _error = openTitles.isNotEmpty
            ? 'Cannot start "${cr.title}": resolve requirement blocker(s) first ($openTitles).'
            : 'Cannot start "${cr.title}": resolve requirement blockers first.',
      );
      return;
    }
    final client = widget.client;
    if (client == null) return;
    setState(() {
      _error = null;
    });
    try {
      final updated = await client.executeChangeRequest(
        widget.projectId,
        cr.id,
        executionMode: cr.executionMode == 'auto' ? null : cr.executionMode,
        schedule: schedule,
      );
      if (!mounted) return;
      final modeLabel = switch (updated.executionMode) {
        'git_worktree' => 'worktree',
        'checkpoint_direct' => 'checkpoint',
        _ => 'auto',
      };
      _setNotice(
        updated.status == 'queued'
            ? 'Queued "${updated.title}" in To Do — will start after ongoing ticket completes'
            : 'Started "${updated.title}" ($modeLabel)',
      );
      await _load(silent: true);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _scheduleBacklogAll(String schedule) async {
    final client = widget.client;
    if (client == null) return;
    setState(() {
      _error = null;
    });
    try {
      final res = await client.scheduleBulkChangeRequests(
        widget.projectId,
        schedule: schedule,
      );
      if (!mounted) return;
      final skippedNote = res.skipped.isNotEmpty
          ? ', ${res.skipped.length} skipped'
          : '';
      _setNotice(
        'Scheduled Backlog: ${res.started.length} started, ${res.queued.length} queued$skippedNote',
      );
      await _load(silent: true);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _orchestrateTodo() async {
    final client = widget.client;
    if (client == null) return;
    setState(() {
      _error = null;
    });
    try {
      final res = await client.orchestrateTodoChangeRequests(widget.projectId);
      if (!mounted) return;
      final skippedNote = res.skipped.isNotEmpty
          ? ', ${res.skipped.length} skipped'
          : '';
      _setNotice(
        'Director orchestrated To Do: ${res.started.length} started, ${res.queued.length} queued$skippedNote',
      );
      await _load(silent: true);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _stopCr(StudioChangeRequestInfo cr) async {
    final client = widget.client;
    if (client == null) return;
    setState(() {
      _error = null;
    });
    try {
      final updated = await client.stopChangeRequest(widget.projectId, cr.id);
      if (!mounted) return;
      _setNotice(
        'Paused "${updated.title}" — partial work and session preserved',
      );
      await _load(silent: true);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _continueCr(
    StudioChangeRequestInfo cr, {
    String? prompt,
    String? schedule,
  }) async {
    final client = widget.client;
    if (client == null) return;
    setState(() {
      _error = null;
    });
    try {
      final updated = await client.continueChangeRequest(
        widget.projectId,
        cr.id,
        prompt: prompt,
        schedule: schedule,
      );
      if (!mounted) return;
      _setNotice(
        updated.status == 'queued'
            ? 'Queued "${updated.title}" to continue after ongoing work'
            : 'Continuing "${updated.title}" from preserved session',
      );
      await _load(silent: true);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _backToInProgressCr(StudioChangeRequestInfo cr) async {
    final note = await showDialog<String>(
      context: context,
      builder: (_) => const BackToInProgressDialog(),
    );
    if (note == null || !mounted) return;
    await _continueCr(cr, prompt: note.isEmpty ? null : note);
  }

  Future<bool> _confirmAndRevertCr(StudioChangeRequestInfo cr) async {
    final client = widget.client;
    if (client == null) return false;
    final usesWorktree =
        cr.executionMode == 'git_worktree' &&
        cr.worktreePath != null &&
        cr.status != 'applied';
    final confirmed = await showConfirmDialog(
      context,
      title: 'Reset Ticket?',
      message: usesWorktree
          ? 'This cancels any running work for "${cr.title}", deletes its isolated Git worktree, removes review/fix subtasks, clears review pins, logs, and jobs, resets original subtasks to pending, and moves it back to Backlog.'
          : 'This cancels any running work for "${cr.title}", restores the project to its pre-execution base checkpoint (saving a safety checkpoint first), removes review/fix subtasks, clears review pins, logs, and jobs, resets original subtasks to pending, and moves it back to Backlog.',
      confirmLabel: 'Reset Ticket',
      confirmKey: const Key('studio-cr-revert-confirm-btn'),
      destructive: true,
    );
    if (!confirmed || !mounted) return false;
    setState(() {
      _error = null;
    });
    try {
      final updated = await client.revertChangeRequest(widget.projectId, cr.id);
      if (!mounted) return false;
      _setNotice('Reverted "${updated.title}" to pre-execution baseline');
      await _load(silent: true);
      return true;
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
      return false;
    }
  }

  Future<bool> _startSubtask(
    StudioChangeRequestInfo cr,
    StudioCrSubtaskInfo st, {
    String? prompt,
  }) async {
    final client = widget.client;
    if (client == null) return false;
    setState(() {
      _error = null;
    });
    try {
      await client.startChangeRequestSubtask(
        widget.projectId,
        cr.id,
        st.id,
        prompt: prompt,
      );
      if (!mounted) return true;
      _setNotice('Started "${st.title}" (${st.roleId})');
      await _load(silent: true);
      return true;
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
      return false;
    }
  }

  Future<bool> _stopSubtask(
    StudioChangeRequestInfo cr,
    StudioCrSubtaskInfo st, {
    bool pause = true,
  }) async {
    final client = widget.client;
    if (client == null) return false;
    setState(() {
      _error = null;
    });
    try {
      await client.stopChangeRequestSubtask(
        widget.projectId,
        cr.id,
        st.id,
        pause: pause,
      );
      if (!mounted) return true;
      _setNotice(
        pause
            ? 'Paused "${st.title}" — session preserved for resume'
            : 'Stopped "${st.title}" — session preserved for resume',
      );
      await _load(silent: true);
      return true;
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
      return false;
    }
  }

  Future<bool> _resumeSubtask(
    StudioChangeRequestInfo cr,
    StudioCrSubtaskInfo st, {
    String? prompt,
    bool freshSession = false,
  }) async {
    final client = widget.client;
    if (client == null) return false;
    setState(() {
      _error = null;
    });
    try {
      await client.resumeChangeRequestSubtask(
        widget.projectId,
        cr.id,
        st.id,
        prompt: prompt,
        freshSession: freshSession,
      );
      if (!mounted) return true;
      _setNotice(
        freshSession
            ? 'Started "${st.title}" fresh (${st.roleId})'
            : 'Resumed "${st.title}" (${st.roleId})',
      );
      await _load(silent: true);
      return true;
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
      return false;
    }
  }

  Future<bool> _confirmAndResetSubtask(
    StudioChangeRequestInfo cr,
    StudioCrSubtaskInfo st,
  ) async {
    final client = widget.client;
    if (client == null) return false;
    final confirmed = await showConfirmDialog(
      context,
      title: 'Reset Subtask?',
      message:
          'This cancels any running job for "${st.title}", clears its logs, jobs, handoff notes, and cost, and returns it to pending.',
      confirmLabel: 'Reset Subtask',
      confirmKey: const Key('studio-subtask-reset-confirm-btn'),
      destructive: true,
    );
    if (!confirmed || !mounted) return false;
    setState(() {
      _error = null;
    });
    try {
      await client.resetChangeRequestSubtask(widget.projectId, cr.id, st.id);
      if (!mounted) return true;
      _setNotice('Reset "${st.title}" to pending');
      await _load(silent: true);
      return true;
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
      return false;
    }
  }

  Future<bool> _retrySubtask(
    StudioChangeRequestInfo cr,
    StudioCrSubtaskInfo st, {
    String? prompt,
    bool freshSession = false,
  }) async {
    final client = widget.client;
    if (client == null) return false;
    setState(() {
      _error = null;
    });
    try {
      await client.retryChangeRequestSubtask(
        widget.projectId,
        cr.id,
        st.id,
        prompt: prompt,
        freshSession: freshSession,
      );
      if (!mounted) return true;
      _setNotice('Retrying "${st.title}" (${st.roleId})');
      await _load(silent: true);
      return true;
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
      return false;
    }
  }

  Future<void> _retryFailedSubtasks(StudioChangeRequestInfo cr) async {
    final failed = cr.subtasks
        .where((s) => s.status == 'failed')
        .toList(growable: false);
    if (failed.isEmpty) return;
    for (final st in failed) {
      final ok = await _retrySubtask(cr, st);
      if (!ok) break;
    }
  }

  Future<void> _createSubtaskInline(StudioChangeRequestInfo cr) async {
    final client = widget.client;
    final title = _addSubtaskCtrl.text.trim();
    if (client == null || title.isEmpty) return;
    try {
      final created = await client.createChangeRequestSubtask(
        widget.projectId,
        cr.id,
        title: title,
      );
      if (!mounted) return;
      setState(() {
        _changeRequests = _changeRequests
            .map(
              (c) => c.id == cr.id
                  ? c.copyWith(subtasks: [...c.subtasks, created])
                  : c,
            )
            .toList(growable: false);
        _addSubtaskCtrl.clear();
        _addingSubtaskCrId = null;
        _expandedCardIds.add(cr.id);
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _updateSubtaskInline(
    StudioChangeRequestInfo cr,
    StudioCrSubtaskInfo st, {
    String? title,
    String? status,
  }) async {
    final client = widget.client;
    if (client == null) return;
    final optimistic = st.copyWith(title: title, status: status);
    setState(() {
      _editingSubtaskId = null;
      _changeRequests = _changeRequests
          .map(
            (c) => c.id == cr.id
                ? c.copyWith(
                    subtasks: c.subtasks
                        .map((item) => item.id == st.id ? optimistic : item)
                        .toList(growable: false),
                  )
                : c,
          )
          .toList(growable: false);
    });
    try {
      final updated = await client.updateChangeRequestSubtask(
        widget.projectId,
        cr.id,
        st.id,
        title: title,
        status: status,
      );
      if (!mounted) return;
      setState(() {
        _changeRequests = _changeRequests
            .map(
              (c) => c.id == cr.id
                  ? c.copyWith(
                      subtasks: c.subtasks
                          .map((item) => item.id == st.id ? updated : item)
                          .toList(growable: false),
                    )
                  : c,
            )
            .toList(growable: false);
      });
    } catch (err) {
      if (mounted) {
        setState(() => _error = err.toString());
        unawaited(_load(silent: true));
      }
    }
  }

  Future<void> _deleteSubtaskInline(
    StudioChangeRequestInfo cr,
    StudioCrSubtaskInfo st,
  ) async {
    final client = widget.client;
    if (client == null) return;
    setState(() {
      _changeRequests = _changeRequests
          .map(
            (c) => c.id == cr.id
                ? c.copyWith(
                    subtasks: c.subtasks
                        .where((item) => item.id != st.id)
                        .toList(growable: false),
                  )
                : c,
          )
          .toList(growable: false);
    });
    try {
      await client.deleteChangeRequestSubtask(widget.projectId, cr.id, st.id);
    } catch (err) {
      if (mounted) {
        setState(() => _error = err.toString());
        unawaited(_load(silent: true));
      }
    }
  }

  Future<void> _moveSubtask(
    _DraggedSubtask dragged,
    String targetCrId,
    int targetIndex,
  ) async {
    final client = widget.client;
    if (client == null) return;
    final sourceCrId = dragged.sourceCrId;
    final subtask = dragged.subtask;
    if (sourceCrId == targetCrId) {
      final parent = _changeRequests
          .where((c) => c.id == targetCrId)
          .firstOrNull;
      if (parent == null) return;
      final list = List<StudioCrSubtaskInfo>.from(parent.subtasks);
      final oldIdx = list.indexWhere((s) => s.id == subtask.id);
      if (oldIdx < 0) return;
      final moved = list.removeAt(oldIdx);
      final insertAt = (targetIndex > oldIdx ? targetIndex - 1 : targetIndex)
          .clamp(0, list.length);
      if (insertAt == oldIdx) return;
      list.insert(insertAt, moved);
      setState(() {
        _changeRequests = _changeRequests
            .map((c) => c.id == targetCrId ? c.copyWith(subtasks: list) : c)
            .toList(growable: false);
      });
      try {
        await client.moveChangeRequestSubtask(
          widget.projectId,
          subtask.id,
          targetChangeRequestId: targetCrId,
          targetIndex: insertAt,
        );
      } catch (err) {
        if (mounted) {
          setState(() => _error = err.toString());
          unawaited(_load(silent: true));
        }
      }
      return;
    }

    final targetParent = _changeRequests
        .where((c) => c.id == targetCrId)
        .firstOrNull;
    if (targetParent == null) return;
    final targetList = List<StudioCrSubtaskInfo>.from(targetParent.subtasks);
    final insertAt = targetIndex.clamp(0, targetList.length);
    final reassigned = subtask.copyWith(changeRequestId: targetCrId);
    targetList.insert(insertAt, reassigned);
    setState(() {
      _expandedCardIds.add(targetCrId);
      _changeRequests = _changeRequests
          .map((c) {
            if (c.id == sourceCrId) {
              return c.copyWith(
                subtasks: c.subtasks
                    .where((s) => s.id != subtask.id)
                    .toList(growable: false),
              );
            }
            if (c.id == targetCrId) {
              return c.copyWith(subtasks: targetList);
            }
            return c;
          })
          .toList(growable: false);
    });
    try {
      await client.moveChangeRequestSubtask(
        widget.projectId,
        subtask.id,
        targetChangeRequestId: targetCrId,
        targetIndex: insertAt,
      );
    } catch (err) {
      if (mounted) {
        setState(() => _error = err.toString());
        unawaited(_load(silent: true));
      }
    }
  }

  Future<void> _showDetail(
    StudioChangeRequestInfo cr, {
    String? initialSubtaskId,
    String? initialSubtaskTab,
  }) async {
    final client = widget.client;
    if (client == null) return;
    final keyMap = _issueKeyMap;
    await showDialog<void>(
      context: context,
      builder: (_) => CrDetailDialog(
        client: client,
        projectId: widget.projectId,
        initialCr: cr,
        columns: _columns,
        initiatives: _initiatives,
        epics: _epics,
        availableAgents: _availableAgents,
        fallbackIssueKey: keyMap[cr.id] ?? 'KAN-1',
        onShowDiff: _showDiff,
        onApply: _applyCr,
        onStop: _stopCr,
        onContinue: _continueCr,
        onRevert: _confirmAndRevertCr,
        onRetrySubtask: _retrySubtask,
        onStartSubtask: _startSubtask,
        onResumeSubtask: _resumeSubtask,
        onStopSubtask: _stopSubtask,
        onResetSubtask: _confirmAndResetSubtask,
        onRequestChanges: _requestChanges,
        onMoveToColumn: _onDropToColumn,
        refreshListenable: _detailRefreshNotifier,
        initialSubtaskId: initialSubtaskId,
        initialSubtaskTab: initialSubtaskTab,
        allChangeRequests: _changeRequests,
        onOpenRelatedCr: (target) => _showDetail(target),
        onChanged: () => unawaited(_load(silent: true)),
      ),
    );
  }

  Future<void> _applyCr(
    StudioChangeRequestInfo cr, {
    bool commit = false,
  }) async {
    final client = widget.client;
    if (client == null) return;
    setState(() {
      _error = null;
    });
    try {
      final updated = await client.applyChangeRequest(
        widget.projectId,
        cr.id,
        commit: commit,
      );
      if (!mounted) return;
      final commitNote =
          updated.commitSha != null && updated.commitSha!.length >= 7
          ? ' (${updated.commitSha!.substring(0, 7)})'
          : '';
      _setNotice(
        commit
            ? 'Applied & committed "${updated.title}"$commitNote'
            : 'Applied "${updated.title}"',
      );
      await _load();
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _runAiReview(StudioChangeRequestInfo cr) async {
    final client = widget.client;
    if (client == null) return;
    setState(() {
      _error = null;
    });
    try {
      await client.triggerChangeRequestReview(widget.projectId, cr.id);
      if (!mounted) return;
      _setNotice('Started AI Review for "${cr.title}"');
      await _load();
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _showDiff(StudioChangeRequestInfo cr) async {
    final client = widget.client;
    if (client == null) return;
    try {
      final diff = await client.diffChangeRequest(widget.projectId, cr.id);
      if (!mounted) return;
      await showDialog<void>(
        context: context,
        builder: (context) => CrDiffDialog(cr: cr, diff: diff),
      );
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _requestChanges(StudioChangeRequestInfo cr) async {
    final client = widget.client;
    if (client == null) return;
    final feedback = await showDialog<String>(
      context: context,
      builder: (_) => const RequestChangesDialog(),
    );
    if (feedback == null || feedback.trim().isEmpty || !mounted) return;
    try {
      await client.requestChangesOnCr(
        widget.projectId,
        cr.id,
        feedback: feedback.trim(),
      );
      await _load();
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _updateCrStatus(
    StudioChangeRequestInfo cr,
    String status, {
    String? columnId,
  }) async {
    final client = widget.client;
    if (client == null) return;
    setState(() {
      _error = null;
    });
    try {
      await client.updateChangeRequest(
        widget.projectId,
        cr.id,
        status: status,
        columnId: columnId,
      );
      await _load(silent: true);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _reorderIntoColumn(
    StudioChangeRequestInfo dragged,
    StudioBoardColumnInfo targetCol,
    List<StudioChangeRequestInfo> visibleItems,
    int insertIndex,
  ) async {
    final client = widget.client;
    if (client == null) return;
    final sourceColId = _columnIdForCr(dragged);
    if (sourceColId != targetCol.id &&
        targetCol.isBuiltIn &&
        dragged.isRequirementBlocked &&
        (targetCol.id == 'todo' || targetCol.id == 'in_progress')) {
      await _onDropToColumn(dragged, targetCol);
      return;
    }
    if (sourceColId == targetCol.id) {
      final isNoOp =
          (insertIndex < visibleItems.length &&
              visibleItems[insertIndex].id == dragged.id) ||
          (insertIndex > 0 && visibleItems[insertIndex - 1].id == dragged.id);
      if (isNoOp) return;
    }

    final fullColItems = _changeRequests
        .where((c) => _columnIdForCr(c) == targetCol.id)
        .toList();
    final oldIdx = fullColItems.indexWhere((c) => c.id == dragged.id);
    final remaining = fullColItems.where((c) => c.id != dragged.id).toList();

    int insertAt;
    if (insertIndex < visibleItems.length) {
      final anchorId = visibleItems[insertIndex].id;
      final anchorIdx = remaining.indexWhere((c) => c.id == anchorId);
      insertAt = anchorIdx >= 0 ? anchorIdx : remaining.length;
    } else {
      final lastOtherVisible = visibleItems.reversed
          .where((c) => c.id != dragged.id)
          .firstOrNull;
      if (lastOtherVisible != null) {
        final lastIdx = remaining.indexWhere(
          (c) => c.id == lastOtherVisible.id,
        );
        insertAt = lastIdx >= 0 ? lastIdx + 1 : remaining.length;
      } else {
        insertAt = remaining.length;
      }
    }
    insertAt = insertAt.clamp(0, remaining.length);
    if (sourceColId == targetCol.id && oldIdx == insertAt) return;

    remaining.insert(insertAt, dragged);

    final rebuilt = <StudioChangeRequestInfo>[];
    for (final col in _columns) {
      if (col.id == targetCol.id) {
        rebuilt.addAll(remaining);
      } else {
        rebuilt.addAll(
          _changeRequests.where(
            (c) => _columnIdForCr(c) == col.id && c.id != dragged.id,
          ),
        );
      }
    }
    final orderedIds = rebuilt.map((c) => c.id).toList(growable: false);
    setState(() => _changeRequests = rebuilt);
    try {
      await client.reorderChangeRequests(widget.projectId, orderedIds);
    } catch (err) {
      if (mounted) {
        setState(() => _error = err.toString());
        unawaited(_load(silent: true));
      }
      return;
    }
    if (sourceColId != targetCol.id) {
      await _onDropToColumn(dragged, targetCol);
    }
  }

  Future<void> _onDropToColumn(
    StudioChangeRequestInfo cr,
    StudioBoardColumnInfo targetCol,
  ) async {
    if (widget.client == null) return;
    if (_columnIdForCr(cr) == targetCol.id) return;
    if (!targetCol.isBuiltIn) {
      setState(() {
        _changeRequests = _changeRequests
            .map((c) => c.id == cr.id ? c.copyWith(columnId: targetCol.id) : c)
            .toList(growable: false);
      });
      await _updateCrStatus(cr, cr.status, columnId: targetCol.id);
      return;
    }
    if (cr.columnId != null && cr.columnId!.isNotEmpty) {
      await _updateCrStatus(cr, cr.status, columnId: '');
      if (!mounted) return;
    }
    final isReqBlocked = cr.isRequirementBlocked;
    if (isReqBlocked &&
        (targetCol.id == 'todo' || targetCol.id == 'in_progress')) {
      final openTitles = cr.openRequirementBlockers
          .map((b) => b.title)
          .join(', ');
      setState(
        () => _error = openTitles.isNotEmpty
            ? 'Cannot move "${cr.title}" to ${targetCol.label}: resolve requirement blocker(s) first ($openTitles).'
            : 'Cannot move "${cr.title}" to ${targetCol.label}: resolve requirement blockers first.',
      );
      return;
    }
    switch (targetCol.id) {
      case 'todo':
        if (cr.status == 'paused') {
          await _updateCrStatus(cr, 'queued');
        } else if (cr.status == 'in_review' ||
            cr.status == 'changes_requested') {
          await _continueCr(cr, schedule: 'queue');
        } else if (cr.status != 'in_progress' && cr.status != 'queued') {
          setState(() => _startingCrIds.add(cr.id));
          try {
            await _executeCr(cr, schedule: 'auto');
          } finally {
            if (mounted && _startingCrIds.contains(cr.id)) {
              setState(() => _startingCrIds.remove(cr.id));
            } else {
              _startingCrIds.remove(cr.id);
            }
          }
        }
      case 'in_progress':
        if (cr.status == 'paused' ||
            cr.status == 'in_review' ||
            cr.status == 'changes_requested') {
          await _continueCr(cr, schedule: 'parallel');
        } else if (cr.status != 'in_progress') {
          await _executeCr(cr, schedule: 'parallel');
        }
      case 'in_review':
        await _updateCrStatus(cr, 'in_review');
      case 'done':
        if (cr.status != 'applied') {
          await _applyCr(cr);
        }
      case 'backlog':
        if (cr.status != 'planned' && cr.status != 'draft') {
          await _updateCrStatus(cr, 'planned');
        }
    }
  }

  Widget _buildInlineSubtaskRow(
    BuildContext context,
    StudioChangeRequestInfo cr,
    StudioCrSubtaskInfo st, {
    required bool interactive,
  }) {
    final colors = AppColors.of(context);
    final isEditing = interactive && _editingSubtaskId == st.id;
    final isFailed = st.status == 'failed';
    final isRunning = st.status == 'running';
    final isPaused = st.status == 'paused';
    final isStopped = st.status == 'cancelled';

    final rowContent = _BoardSubtaskRowShell(
      rowKey: Key('studio-subtask-row-${st.id}'),
      interactive: interactive,
      isEditing: isEditing,
      isFailed: isFailed,
      onOpen: interactive
          ? () => unawaited(_showDetail(cr, initialSubtaskId: st.id))
          : null,
      builder: (context, hovered) => Row(
        crossAxisAlignment: CrossAxisAlignment.center,
        children: [
          if (interactive)
            Padding(
              padding: const EdgeInsets.only(right: 2),
              child: Icon(
                Icons.drag_indicator,
                size: 12,
                color: colors.mutedForeground.withValues(
                  alpha: hovered ? 0.85 : 0.3,
                ),
              ),
            ),
          TapSurface(
            key: Key('studio-subtask-toggle-${st.id}'),
            borderRadius: BorderRadius.circular(10),
            tooltip: isRunning
                ? 'Running'
                : (st.status == 'completed' ? 'Reopen subtask' : 'Mark done'),
            onTap: interactive && !isRunning
                ? () => unawaited(
                    _updateSubtaskInline(
                      cr,
                      st,
                      status: st.status == 'completed'
                          ? 'pending'
                          : 'completed',
                    ),
                  )
                : null,
            child: Padding(
              padding: const EdgeInsets.all(1),
              child: subtaskStatusIcon(colors, st.status, size: 13.5),
            ),
          ),
          const SizedBox(width: 6),
          Expanded(
            child: isEditing
                ? Row(
                    children: [
                      Expanded(
                        child: SizedBox(
                          height: 28,
                          child: TextField(
                            key: Key('studio-subtask-edit-input-${st.id}'),
                            controller: _editSubtaskCtrl,
                            autofocus: true,
                            style: TextStyle(
                              fontSize: 13.0,
                              color: colors.foreground,
                            ),
                            onSubmitted: (v) {
                              final t = v.trim();
                              if (t.isNotEmpty) {
                                unawaited(
                                  _updateSubtaskInline(cr, st, title: t),
                                );
                              }
                            },
                            decoration: boardInputDecoration(
                              colors,
                              height: 28,
                              fillColor: colors.background,
                              contentPadding: const EdgeInsets.symmetric(
                                horizontal: 6,
                                vertical: 4,
                              ),
                            ),
                          ),
                        ),
                      ),
                      TapSurface(
                        key: Key('studio-subtask-edit-save-${st.id}'),
                        borderRadius: AppRadii.radiusXs,
                        onTap: () {
                          final t = _editSubtaskCtrl.text.trim();
                          if (t.isNotEmpty) {
                            unawaited(_updateSubtaskInline(cr, st, title: t));
                          }
                        },
                        child: const Padding(
                          padding: EdgeInsets.all(2),
                          child: Icon(Icons.check, size: 13),
                        ),
                      ),
                    ],
                  )
                : Text(
                    st.title,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(
                      fontSize: 12.5,
                      height: 1.35,
                      color: isFailed
                          ? colors.toneTextColor(AppTone.destructive)
                          : (st.status == 'completed'
                                ? colors.mutedForeground
                                : colors.foreground),
                      decoration: st.status == 'completed'
                          ? TextDecoration.lineThrough
                          : null,
                    ),
                  ),
          ),
          if (!isEditing) ...[
            if (interactive && isRunning && cr.status != 'applied')
              Padding(
                padding: const EdgeInsets.only(left: 4),
                child: TapSurface(
                  key: Key('studio-cr-card-subtask-stop-${cr.id}-${st.id}'),
                  borderRadius: AppRadii.radiusXs,
                  tooltip: 'Pause subtask',
                  semanticLabel: 'Pause subtask',
                  onTap: () => unawaited(_stopSubtask(cr, st, pause: true)),
                  child: Padding(
                    padding: const EdgeInsets.all(2),
                    child: Icon(
                      Icons.pause_outlined,
                      size: 13,
                      color: colors.toneTextColor(AppTone.warning),
                    ),
                  ),
                ),
              ),
            if (interactive &&
                (isPaused || isStopped) &&
                cr.status != 'applied')
              Padding(
                padding: const EdgeInsets.only(left: 4),
                child: TapSurface(
                  key: Key('studio-cr-card-subtask-resume-${cr.id}-${st.id}'),
                  borderRadius: AppRadii.radiusXs,
                  tooltip: isStopped && st.jobId == null
                      ? 'Start subtask'
                      : 'Resume subtask',
                  semanticLabel: isStopped && st.jobId == null
                      ? 'Start subtask'
                      : 'Resume subtask',
                  onTap: () => unawaited(
                    _resumeSubtask(
                      cr,
                      st,
                      freshSession: isStopped && st.jobId == null,
                    ),
                  ),
                  child: Padding(
                    padding: const EdgeInsets.all(2),
                    child: Icon(
                      Icons.play_arrow_rounded,
                      size: 14,
                      color: isPaused
                          ? colors.toneTextColor(AppTone.info)
                          : colors.foreground,
                    ),
                  ),
                ),
              ),
            if (interactive && isFailed && cr.status != 'applied')
              Padding(
                padding: const EdgeInsets.only(left: 4),
                child: TapSurface(
                  key: Key('studio-cr-card-subtask-retry-${cr.id}-${st.id}'),
                  borderRadius: AppRadii.radiusXs,
                  tooltip: 'Retry failed subtask',
                  semanticLabel: 'Retry failed subtask',
                  onTap: () => unawaited(_retrySubtask(cr, st)),
                  child: Padding(
                    padding: const EdgeInsets.all(2),
                    child: Icon(
                      Icons.refresh,
                      size: 13,
                      color: colors.toneTextColor(AppTone.destructive),
                    ),
                  ),
                ),
              ),
            if (interactive && hovered) ...[
              const SizedBox(width: 4),
              if (st.status == 'pending' && cr.status != 'applied')
                TapSurface(
                  key: Key('studio-cr-card-subtask-start-${cr.id}-${st.id}'),
                  tooltip: 'Start subtask',
                  semanticLabel: 'Start subtask',
                  borderRadius: AppRadii.radiusXs,
                  onTap: () => unawaited(_startSubtask(cr, st)),
                  child: Padding(
                    padding: const EdgeInsets.all(2),
                    child: Icon(
                      Icons.play_arrow_rounded,
                      size: 14,
                      color: colors.mutedForeground,
                    ),
                  ),
                ),
              if (st.status != 'pending' && cr.status != 'applied')
                TapSurface(
                  key: Key('studio-cr-card-subtask-reset-${cr.id}-${st.id}'),
                  tooltip: 'Reset subtask',
                  semanticLabel: 'Reset subtask',
                  borderRadius: AppRadii.radiusXs,
                  onTap: () => unawaited(_confirmAndResetSubtask(cr, st)),
                  child: Padding(
                    padding: const EdgeInsets.all(2),
                    child: Icon(
                      Icons.restart_alt,
                      size: 13,
                      color: colors.mutedForeground,
                    ),
                  ),
                ),
              TapSurface(
                key: Key('studio-subtask-edit-${st.id}'),
                tooltip: 'Edit subtask',
                semanticLabel: 'Edit subtask',
                borderRadius: AppRadii.radiusXs,
                onTap: () {
                  _editSubtaskCtrl.text = st.title;
                  setState(() => _editingSubtaskId = st.id);
                },
                child: Padding(
                  padding: const EdgeInsets.all(2),
                  child: Icon(
                    Icons.edit_outlined,
                    size: 12.5,
                    color: colors.mutedForeground,
                  ),
                ),
              ),
              TapSurface(
                key: Key('studio-subtask-delete-${st.id}'),
                tooltip: 'Delete subtask',
                semanticLabel: 'Delete subtask',
                borderRadius: AppRadii.radiusXs,
                onTap: () => unawaited(_deleteSubtaskInline(cr, st)),
                child: Padding(
                  padding: const EdgeInsets.all(2),
                  child: Icon(
                    Icons.close,
                    size: 12.5,
                    color: colors.mutedForeground,
                  ),
                ),
              ),
            ],
          ],
        ],
      ),
    );

    if (!interactive || widget.client == null || isEditing) {
      return rowContent;
    }
    void endSubtaskDrag() {
      _dragAutoScroll.stopDrag();
      if (mounted && _draggingSubtaskId != null) {
        setState(() => _draggingSubtaskId = null);
      } else {
        _draggingSubtaskId = null;
      }
    }

    return Draggable<_DraggedSubtask>(
      data: _DraggedSubtask(sourceCrId: cr.id, subtask: st),
      dragAnchorStrategy: pointerDragAnchorStrategy,
      onDragStarted: () {
        setState(() => _draggingSubtaskId = st.id);
        _dragAutoScroll.startDrag();
      },
      onDragCompleted: endSubtaskDrag,
      onDragEnd: (_) => endSubtaskDrag(),
      onDraggableCanceled: (_, _) => endSubtaskDrag(),
      feedback: Transform.translate(
        offset: const Offset(-16, -16),
        child: Material(
          elevation: 6,
          color: Colors.transparent,
          child: Container(
            width: 240,
            padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 6),
            decoration: BoxDecoration(
              color: colors.card,
              borderRadius: BorderRadius.circular(6),
              border: Border.all(color: colors.info, width: 1.5),
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                subtaskStatusIcon(colors, st.status, size: 13),
                const SizedBox(width: 6),
                Expanded(
                  child: Text(
                    st.title,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(
                      fontSize: 13.5,
                      fontWeight: FontWeight.w600,
                      color: colors.foregroundStrong,
                    ),
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
      childWhenDragging: Opacity(opacity: 0.3, child: rowContent),
      child: rowContent,
    );
  }

  Widget _buildCrCardBody(
    BuildContext context,
    StudioChangeRequestInfo cr,
    String issueKey, {
    required bool interactive,
    bool highlightSubtaskTarget = false,
  }) {
    final colors = AppColors.of(context);
    final isStarting = _startingCrIds.contains(cr.id);
    final isDone =
        cr.status == 'applied' ||
        cr.status == 'cancelled' ||
        _columnIdForCr(cr) == 'done';
    final isRunning = cr.status == 'in_progress';
    final isInReview = cr.status == 'in_review';
    final hasRunningReview =
        isInReview &&
        cr.subtasks.any((s) => s.kind == 'review' && s.status == 'running');
    final hasPausedReview =
        isInReview &&
        cr.subtasks.any((s) => s.kind == 'review' && s.status == 'paused');
    final isReviewInterrupted =
        isInReview &&
        !hasRunningReview &&
        cr.lastReviewVerdict == null &&
        (cr.attentionReason == 'interrupted' || hasPausedReview);
    final hasDiffSource =
        isRunning ||
        isInReview ||
        cr.status == 'applied' ||
        cr.baseCheckpointId != null ||
        cr.headCheckpointId != null ||
        cr.worktreePath != null;

    final subtasks = cr.subtasks;
    final doneCount = subtasks.where((s) => s.status == 'completed').length;
    final failedCount = subtasks.where((s) => s.status == 'failed').length;
    final runningSubtaskCount = subtasks
        .where((s) => s.status == 'running')
        .length;
    final hasFailedSubtask = failedCount > 0;
    final progress = subtasks.isEmpty ? 0.0 : doneCount / subtasks.length;
    final progressColor = hasFailedSubtask
        ? colors.destructive
        : (subtasks.isNotEmpty && doneCount == subtasks.length
              ? colors.success
              : (runningSubtaskCount > 0 || isRunning
                    ? colors.info
                    : colors.mutedForeground));

    final isExpanded =
        _expandedCardIds.contains(cr.id) || _addingSubtaskCrId == cr.id;
    final showSubtaskArea =
        !isDone && (subtasks.isNotEmpty || _addingSubtaskCrId == cr.id);
    final calloutSubtask = subtasks
        .where(
          (s) =>
              s.status == 'failed' ||
              s.status == 'running' ||
              s.status == 'waiting_approval' ||
              s.status == 'waiting_question',
        )
        .firstOrNull;

    final hasDirtySubtask = subtasks.any(
      (s) => s.status != 'pending' || s.kind != 'implementation',
    );
    final canReset =
        !isDone &&
        (hasDiffSource ||
            cr.status == 'in_progress' ||
            cr.status == 'queued' ||
            cr.status == 'paused' ||
            cr.status == 'in_review' ||
            cr.status == 'changes_requested' ||
            hasDirtySubtask);
    final menuItems = <MenuItem<String>>[];
    if (interactive) {
      if (!isDone && !isRunning && !isInReview) {
        final canContinue =
            cr.status == 'paused' || cr.status == 'changes_requested';
        menuItems.add(
          MenuItem(
            value: canContinue ? 'continue' : 'execute',
            label: canContinue
                ? 'Continue'
                : (isStarting ? 'Starting…' : 'Execute'),
            icon: canContinue ? Icons.play_arrow : Icons.bolt,
            itemKey: Key(
              canContinue
                  ? 'studio-cr-continue-${cr.id}'
                  : 'studio-cr-execute-${cr.id}',
            ),
            enabled: !isStarting,
          ),
        );
        if (cr.status == 'queued') {
          menuItems.add(
            MenuItem(
              value: 'stop',
              label: 'Pause',
              icon: Icons.pause_outlined,
              itemKey: Key('studio-cr-pause-${cr.id}'),
            ),
          );
        }
        if (hasDiffSource) {
          menuItems.add(
            MenuItem(
              value: 'diff',
              label: 'Inspect Diff',
              icon: Icons.difference_outlined,
              itemKey: Key('studio-cr-diff-${cr.id}'),
            ),
          );
        }
        if (canReset) {
          menuItems.add(
            MenuItem(
              value: 'revert',
              label: 'Revert Ticket',
              icon: Icons.undo,
              destructive: true,
              itemKey: Key('studio-cr-revert-${cr.id}'),
            ),
          );
        }
      } else if (isRunning) {
        if (hasFailedSubtask) {
          menuItems.add(
            MenuItem(
              value: 'retry_failed',
              label: 'Retry Failed',
              icon: Icons.refresh,
              itemKey: Key('studio-cr-retry-failed-${cr.id}'),
            ),
          );
        }
        menuItems.addAll([
          MenuItem(
            value: 'stop',
            label: 'Stop',
            icon: Icons.pause_outlined,
            itemKey: Key('studio-cr-stop-${cr.id}'),
          ),
          MenuItem(
            value: 'diff',
            label: 'Inspect Diff',
            icon: Icons.difference_outlined,
            itemKey: Key('studio-cr-diff-${cr.id}'),
          ),
          MenuItem(
            value: 'apply',
            label: cr.executionMode == 'git_worktree'
                ? 'Apply Changes'
                : 'Mark Done (No Commit)',
            icon: Icons.check,
            itemKey: Key('studio-cr-apply-${cr.id}'),
          ),
          MenuItem(
            value: 'request_changes',
            label: 'Request Changes',
            icon: Icons.rate_review_outlined,
            itemKey: Key('studio-cr-changes-${cr.id}'),
          ),
          if (canReset)
            MenuItem(
              value: 'revert',
              label: 'Revert Ticket',
              icon: Icons.undo,
              destructive: true,
              itemKey: Key('studio-cr-revert-${cr.id}'),
            ),
        ]);
      } else if (isInReview) {
        final isWorktree = cr.executionMode == 'git_worktree';
        final commitLabel = isWorktree ? 'Apply & Commit' : 'Commit';
        final doneNoCommitLabel = isWorktree
            ? 'Apply (No Commit)'
            : 'Mark Done (No Commit)';
        final needsFixes =
            cr.lastReviewVerdict == 'escalated' ||
            cr.lastReviewVerdict == 'changes_requested';
        if (hasRunningReview) {
          menuItems.add(
            MenuItem(
              value: 'stop',
              label: 'Stop',
              icon: Icons.pause_outlined,
              itemKey: Key('studio-cr-stop-${cr.id}'),
            ),
          );
        }
        if (isReviewInterrupted) {
          menuItems.add(
            MenuItem(
              value: 'continue',
              label: 'Continue',
              icon: Icons.play_arrow,
              itemKey: Key('studio-cr-continue-${cr.id}'),
            ),
          );
        }
        if (needsFixes) {
          menuItems.add(
            MenuItem(
              value: 'back_in_progress',
              label: 'Back to In Progress',
              icon: Icons.replay,
              itemKey: Key('studio-cr-back-in-progress-${cr.id}'),
            ),
          );
        }
        menuItems.addAll([
          MenuItem(
            value: 'apply_commit',
            label: commitLabel,
            icon: Icons.commit,
            itemKey: Key('studio-cr-apply-commit-${cr.id}'),
          ),
          MenuItem(
            value: 'apply',
            label: doneNoCommitLabel,
            icon: Icons.check,
            itemKey: Key('studio-cr-apply-${cr.id}'),
          ),
          MenuItem(
            value: 'ai_review',
            label: (needsFixes || cr.lastReviewVerdict == 'approved')
                ? 'Re-run AI Review'
                : 'Run AI Review',
            icon: Icons.auto_awesome_outlined,
            itemKey: Key('studio-cr-ai-review-${cr.id}'),
          ),
          MenuItem(
            value: 'diff',
            label: 'Inspect Diff',
            icon: Icons.difference_outlined,
            itemKey: Key('studio-cr-diff-${cr.id}'),
          ),
          if (!needsFixes)
            MenuItem(
              value: 'request_changes',
              label: 'Request Changes',
              icon: Icons.rate_review_outlined,
              itemKey: Key('studio-cr-changes-${cr.id}'),
            ),
          MenuItem(
            value: 'revert',
            label: 'Revert Ticket',
            icon: Icons.undo,
            destructive: true,
            itemKey: Key('studio-cr-revert-${cr.id}'),
          ),
        ]);
      } else if (hasDiffSource || canReset) {
        menuItems.addAll([
          if (hasDiffSource)
            MenuItem(
              value: 'diff',
              label: 'Inspect Diff',
              icon: Icons.difference_outlined,
              itemKey: Key('studio-cr-diff-${cr.id}'),
            ),
          MenuItem(
            value: 'revert',
            label: 'Revert Ticket',
            icon: Icons.undo,
            destructive: true,
            itemKey: Key('studio-cr-revert-${cr.id}'),
          ),
        ]);
      }
      if (!isDone) {
        menuItems.add(
          MenuItem(
            value: 'add_subtask',
            label: 'Add subtask',
            icon: Icons.add,
            itemKey: Key('studio-cr-add-subtask-menu-${cr.id}'),
            dividerBefore: menuItems.isNotEmpty,
          ),
        );
      }
      menuItems.add(
        MenuItem(
          value: 'logs',
          label: 'View Details & Logs',
          icon: Icons.subject,
          itemKey: Key('studio-cr-logs-${cr.id}'),
          dividerBefore: menuItems.isNotEmpty,
        ),
      );
    }

    final accentColor = (hasFailedSubtask || cr.isRequirementBlocked)
        ? colors.destructive
        : ((isRunning || runningSubtaskCount > 0 || hasRunningReview)
              ? colors.info
              : null);
    final borderColor = highlightSubtaskTarget
        ? colors.info
        : ((hasFailedSubtask || cr.isRequirementBlocked)
              ? colors.tintBorder(colors.destructive)
              : (accentColor != null
                    ? colors.tintBorder(colors.info)
                    : colors.hairline));

    final unifiedStatus = switch ((
      isStarting,
      hasFailedSubtask,
      hasRunningReview,
      cr.lastReviewVerdict,
      cr.status,
    )) {
      (true, _, _, _, _) => (label: 'Starting…', tone: AppTone.info),
      (_, true, _, _, _) => (
        label: '$failedCount failed',
        tone: AppTone.destructive,
      ),
      (_, _, true, _, _) => (
        label: 'AI Review R${cr.reviewRound > 0 ? cr.reviewRound : 1}',
        tone: AppTone.info,
      ),
      (_, _, _, 'approved', 'in_review') => (
        label: 'Approved${cr.reviewRound > 0 ? ' R${cr.reviewRound}' : ''}',
        tone: AppTone.success,
      ),
      (_, _, _, 'changes_requested', 'in_review') => (
        label: 'Changes Req${cr.reviewRound > 0 ? ' R${cr.reviewRound}' : ''}',
        tone: AppTone.warning,
      ),
      (_, _, _, 'escalated', 'in_review') => (
        label: 'Escalated${cr.reviewRound > 0 ? ' R${cr.reviewRound}' : ''}',
        tone: AppTone.destructive,
      ),
      (_, _, _, _, 'in_review') when isReviewInterrupted => (
        label: cr.attentionReason == 'interrupted' ? 'Interrupted' : 'Paused',
        tone: AppTone.warning,
      ),
      (_, _, _, _, 'in_review') when cr.reviewQueuePosition != null => (
        label: 'Review #${cr.reviewQueuePosition}',
        tone: AppTone.info,
      ),
      (_, _, _, _, 'blocked') => (
        label: cr.openRequirementBlockers.isNotEmpty
            ? 'Blocked (${cr.openRequirementBlockers.length})'
            : 'Blocked',
        tone: AppTone.destructive,
      ),
      (_, _, _, _, 'queued') => (label: 'Queued', tone: AppTone.warning),
      (_, _, _, _, 'paused') => (
        label: cr.attentionReason == 'interrupted' ? 'Interrupted' : 'Paused',
        tone: AppTone.warning,
      ),
      (_, _, _, _, 'changes_requested') => (
        label: 'Changes Req',
        tone: AppTone.warning,
      ),
      (_, _, _, _, 'draft') => (label: 'Draft', tone: AppTone.neutral),
      (_, _, _, _, 'cancelled') => (
        label: 'Cancelled',
        tone: AppTone.neutral,
      ),
      _ => null,
    };

    final hasMetaRow =
        (cr.commitSha != null && cr.commitSha!.length >= 7) ||
        cr.dependsOn.isNotEmpty ||
        cr.ownedPaths.isNotEmpty ||
        (isDone && cr.lastReviewVerdict != null);

    return _BoardCardShell(
      borderColor: borderColor,
      backgroundColor: highlightSubtaskTarget
          ? colors.info.withValues(alpha: 0.08)
          : colors.card,
      accentColor: accentColor,
      borderWidth: highlightSubtaskTarget ? 2 : 1,
      onTap: interactive ? () => unawaited(_showDetail(cr)) : null,
      builder: (context, hovered) => Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        mainAxisSize: MainAxisSize.min,
        children: [
          Row(
            crossAxisAlignment: CrossAxisAlignment.center,
            children: [
              Expanded(
                child: Wrap(
                  spacing: 6,
                  runSpacing: 4,
                  crossAxisAlignment: WrapCrossAlignment.center,
                  children: [
                    Text(
                      issueKey,
                      key: Key('studio-cr-key-${cr.id}'),
                      style: AppTypography.monoStyle(
                        12.0,
                        color: colors.mutedForeground,
                      ),
                    ),
                    if (cr.repoAlias != null &&
                        cr.repoAlias!.trim().isNotEmpty &&
                        cr.repoAlias!.trim() != 'primary')
                      StatusBadge(
                        label: cr.repoAlias!.trim(),
                        tone: AppTone.info,
                      ),
                    if (_epicTitleFor(cr.epicId) case final epicTitle?)
                      StatusBadge(
                        label: epicTitle,
                        tone: AppTone.neutral,
                      ),
                    PriorityBadge(priority: cr.priority, compact: true),
                    if (unifiedStatus != null)
                      StatusBadge(
                        label: unifiedStatus.label,
                        tone: unifiedStatus.tone,
                      ),
                  ],
                ),
              ),
              const SizedBox(width: 6),
              KeyedSubtree(
                key: Key('studio-cr-assignee-${cr.id}'),
                child: AssigneeAvatar(assignee: cr.assignee, size: 20),
              ),
              if (interactive && menuItems.isNotEmpty) ...[
                const SizedBox(width: 2),
                AnimatedOpacity(
                  duration: const Duration(milliseconds: 120),
                  opacity: hovered ? 1.0 : 0.4,
                  child: PopupMenu<String>(
                    key: Key('studio-cr-menu-${cr.id}'),
                    tooltip: 'Task actions',
                    borderRadius: AppRadii.radiusFull,
                    items: menuItems,
                    onSelected: (choice) {
                      switch (choice) {
                        case 'execute':
                          unawaited(_executeCr(cr, schedule: 'auto'));
                        case 'continue':
                          unawaited(_continueCr(cr));
                        case 'back_in_progress':
                          unawaited(_backToInProgressCr(cr));
                        case 'stop':
                          unawaited(_stopCr(cr));
                        case 'retry_failed':
                          unawaited(_retryFailedSubtasks(cr));
                        case 'diff':
                          unawaited(_showDiff(cr));
                        case 'apply_commit':
                          unawaited(_applyCr(cr, commit: true));
                        case 'apply':
                          unawaited(_applyCr(cr));
                        case 'ai_review':
                          unawaited(_runAiReview(cr));
                        case 'request_changes':
                          unawaited(_requestChanges(cr));
                        case 'revert':
                          unawaited(_confirmAndRevertCr(cr));
                        case 'add_subtask':
                          _addSubtaskCtrl.clear();
                          setState(() {
                            _expandedCardIds.add(cr.id);
                            _addingSubtaskCrId = cr.id;
                          });
                        case 'logs':
                          unawaited(_showDetail(cr));
                      }
                    },
                    child: SizedBox(
                      width: 24,
                      height: 24,
                      child: Icon(
                        Icons.more_horiz,
                        size: 15,
                        color: colors.mutedForeground,
                      ),
                    ),
                  ),
                ),
              ],
            ],
          ),
          const SizedBox(height: 7),
          Text(
            cr.title,
            maxLines: 2,
            overflow: TextOverflow.ellipsis,
            style: TextStyle(
              fontSize: 13.5,
              fontWeight: FontWeight.w600,
              height: 1.35,
              color: colors.foregroundStrong,
            ),
          ),
          if (hasMetaRow) ...[
            const SizedBox(height: 6),
            Wrap(
              spacing: 10,
              runSpacing: 4,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                if (isDone && cr.lastReviewVerdict != null)
                  Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Icon(
                        cr.lastReviewVerdict == 'approved'
                            ? Icons.verified_outlined
                            : Icons.rate_review_outlined,
                        size: 12,
                        color: switch (cr.lastReviewVerdict) {
                          'approved' => colors.success,
                          'changes_requested' => colors.warning,
                          'escalated' => colors.destructive,
                          _ => colors.info,
                        },
                      ),
                      const SizedBox(width: 3),
                      Text(
                        switch (cr.lastReviewVerdict) {
                          'approved' =>
                            'Approved${cr.reviewRound > 0 ? ' R${cr.reviewRound}' : ''}',
                          'changes_requested' => 'Changes Req',
                          'escalated' => 'Escalated',
                          _ => cr.lastReviewVerdict!,
                        },
                        style: TextStyle(
                          fontSize: 12.0,
                          fontWeight: FontWeight.w500,
                          color: switch (cr.lastReviewVerdict) {
                            'approved' => colors.success,
                            'changes_requested' => colors.warning,
                            'escalated' => colors.destructive,
                            _ => colors.mutedForeground,
                          },
                        ),
                      ),
                    ],
                  ),
                if (cr.commitSha != null && cr.commitSha!.length >= 7)
                  Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Icon(
                        Icons.commit,
                        size: 12,
                        color: colors.mutedForeground,
                      ),
                      const SizedBox(width: 3),
                      Text(
                        cr.commitSha!.substring(0, 7),
                        style: AppTypography.monoStyle(
                          12.0,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ],
                  ),
                if (cr.dependsOn.isNotEmpty)
                  Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Icon(
                        Icons.link,
                        size: 12,
                        color: colors.mutedForeground,
                      ),
                      const SizedBox(width: 3),
                      Text(
                        '${cr.dependsOn.length} ${cr.dependsOn.length == 1 ? 'dep' : 'deps'}',
                        style: AppTypography.monoStyle(
                          12.0,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ],
                  ),
                if (cr.ownedPaths.isNotEmpty)
                  Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Icon(
                        Icons.insert_drive_file_outlined,
                        size: 11.5,
                        color: colors.mutedForeground,
                      ),
                      const SizedBox(width: 3),
                      Text(
                        '${cr.ownedPaths.length} ${cr.ownedPaths.length == 1 ? 'file' : 'files'}',
                        style: AppTypography.monoStyle(
                          12.0,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ],
                  ),
              ],
            ),
          ],
          if (highlightSubtaskTarget && !isExpanded)
            Padding(
              padding: const EdgeInsets.only(top: 6),
              child: Text(
                'Drop to move subtask here',
                style: TextStyle(
                  fontSize: 12.5,
                  fontWeight: FontWeight.w600,
                  color: colors.info,
                ),
              ),
            ),
          if (subtasks.isNotEmpty) ...[
            const SizedBox(height: 9),
            if (isDone)
              TapSurface(
                key: Key('studio-cr-subtasks-summary-${cr.id}'),
                borderRadius: AppRadii.radiusSm,
                color: colors.secondary.withValues(alpha: 0.7),
                onTap: interactive ? () => unawaited(_showDetail(cr)) : null,
                child: Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 8,
                    vertical: 5,
                  ),
                  child: Row(
                    children: [
                      Icon(
                        Icons.checklist_outlined,
                        size: 14,
                        color: hasFailedSubtask
                            ? colors.destructive
                            : (doneCount == subtasks.length
                                  ? colors.success
                                  : colors.mutedForeground),
                      ),
                      const SizedBox(width: 6),
                      Expanded(
                        child: Text(
                          doneCount == subtasks.length
                              ? '${subtasks.length} ${subtasks.length == 1 ? 'subtask' : 'subtasks'}'
                              : '$doneCount/${subtasks.length} subtasks',
                          key: Key('studio-cr-progress-${cr.id}'),
                          style: TextStyle(
                            fontSize: 12.5,
                            fontWeight: FontWeight.w500,
                            color: hasFailedSubtask
                                ? colors.toneTextColor(AppTone.destructive)
                                : (doneCount == subtasks.length
                                      ? colors.toneTextColor(AppTone.success)
                                      : colors.mutedForeground),
                          ),
                        ),
                      ),
                      Icon(
                        Icons.chevron_right,
                        size: 14,
                        color: colors.mutedForeground,
                      ),
                    ],
                  ),
                ),
              )
            else
              TapSurface(
                key: Key('studio-cr-expand-${cr.id}'),
                borderRadius: AppRadii.radiusXs,
                onTap: interactive
                    ? () {
                        setState(() {
                          if (isExpanded) {
                            _expandedCardIds.remove(cr.id);
                            if (_addingSubtaskCrId == cr.id) {
                              _addSubtaskCtrl.clear();
                              _addingSubtaskCrId = null;
                            }
                            if (_editingSubtaskId != null &&
                                cr.subtasks.any(
                                  (s) => s.id == _editingSubtaskId,
                                )) {
                              _editingSubtaskId = null;
                            }
                          } else {
                            _expandedCardIds.add(cr.id);
                          }
                        });
                      }
                    : null,
                child: Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 2,
                    vertical: 3,
                  ),
                  child: Row(
                    children: [
                      Expanded(
                        child: ClipRRect(
                          borderRadius: BorderRadius.circular(3),
                          child: LinearProgressIndicator(
                            value: progress,
                            minHeight: 3.5,
                            backgroundColor: colors.secondary,
                            valueColor: AlwaysStoppedAnimation<Color>(
                              progressColor,
                            ),
                          ),
                        ),
                      ),
                      const SizedBox(width: 8),
                      Text(
                        '$doneCount/${subtasks.length}',
                        key: Key('studio-cr-progress-${cr.id}'),
                        style: AppTypography.monoStyle(
                          12.0,
                          color: hasFailedSubtask
                              ? colors.toneTextColor(AppTone.destructive)
                              : (doneCount == subtasks.length
                                    ? colors.toneTextColor(AppTone.success)
                                    : colors.mutedForeground),
                        ),
                      ),
                      const SizedBox(width: 2),
                      Icon(
                        isExpanded ? Icons.expand_less : Icons.expand_more,
                        size: 15,
                        color: colors.mutedForeground,
                      ),
                    ],
                  ),
                ),
              ),
          ],
          if (!isDone && !isExpanded && calloutSubtask != null) ...[
            const SizedBox(height: 5),
            TapSurface(
              borderRadius: AppRadii.radiusSm,
              color: calloutSubtask.status == 'failed'
                  ? colors.tintFill(colors.destructive)
                  : colors.tintFill(colors.info),
              onTap: interactive
                  ? () => unawaited(
                      _showDetail(cr, initialSubtaskId: calloutSubtask.id),
                    )
                  : null,
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 5),
                child: Row(
                  children: [
                    subtaskStatusIcon(colors, calloutSubtask.status, size: 13),
                    const SizedBox(width: 6),
                    Expanded(
                      child: Text(
                        calloutSubtask.title,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(
                          fontSize: 12.0,
                          fontWeight: FontWeight.w500,
                          color: calloutSubtask.status == 'failed'
                              ? colors.toneTextColor(AppTone.destructive)
                              : colors.toneTextColor(AppTone.info),
                        ),
                      ),
                    ),
                    const SizedBox(width: 4),
                    Icon(
                      Icons.chevron_right,
                      size: 13,
                      color: colors.mutedForeground,
                    ),
                  ],
                ),
              ),
            ),
          ],
          if (showSubtaskArea)
            AnimatedSize(
              key: ValueKey('studio-cr-subtasks-anim-${cr.id}'),
              alignment: Alignment.topCenter,
              duration: const Duration(milliseconds: 160),
              curve: Curves.easeOut,
              child: isExpanded
                  ? Padding(
                      padding: const EdgeInsets.only(top: 4),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: [
                          for (var i = 0; i < subtasks.length; i++)
                            if (interactive && widget.client != null)
                              ReorderDropTarget<_DraggedSubtask>(
                                key: Key('studio-subtask-target-${cr.id}-$i'),
                                padding: const EdgeInsets.symmetric(
                                  vertical: 1.5,
                                ),
                                canAccept: (dragged, placement) {
                                  if (dragged.sourceCrId != cr.id) return true;
                                  final oldIdx = subtasks.indexWhere(
                                    (s) => s.id == dragged.subtask.id,
                                  );
                                  if (oldIdx < 0 ||
                                      dragged.subtask.id == subtasks[i].id) {
                                    return false;
                                  }
                                  final targetIdx =
                                      placement == ReorderDropPlacement.before
                                      ? i
                                      : i + 1;
                                  return targetIdx != oldIdx &&
                                      targetIdx != oldIdx + 1;
                                },
                                onAccept: (dragged, placement) {
                                  final targetIdx =
                                      placement == ReorderDropPlacement.before
                                      ? i
                                      : i + 1;
                                  unawaited(
                                    _moveSubtask(dragged, cr.id, targetIdx),
                                  );
                                },
                                child: _buildInlineSubtaskRow(
                                  context,
                                  cr,
                                  subtasks[i],
                                  interactive: interactive,
                                ),
                              )
                            else
                              Padding(
                                padding: const EdgeInsets.symmetric(
                                  vertical: 1.5,
                                ),
                                child: _buildInlineSubtaskRow(
                                  context,
                                  cr,
                                  subtasks[i],
                                  interactive: interactive,
                                ),
                              ),
                          if (interactive &&
                              widget.client != null &&
                              subtasks.isNotEmpty)
                            DragTarget<_DraggedSubtask>(
                              onWillAcceptWithDetails: (details) =>
                                  details.data.sourceCrId != cr.id ||
                                  details.data.subtask.id != subtasks.last.id,
                              onAcceptWithDetails: (details) => unawaited(
                                _moveSubtask(
                                  details.data,
                                  cr.id,
                                  subtasks.length,
                                ),
                              ),
                              builder: (context, candidateData, _) {
                                final active = candidateData.isNotEmpty;
                                return SizedBox(
                                  key: Key('studio-subtask-tail-${cr.id}'),
                                  height: 18,
                                  child: active
                                      ? const Align(
                                          alignment: Alignment.topCenter,
                                          child: ReorderInsertionIndicator(),
                                        )
                                      : null,
                                );
                              },
                            ),
                          if (interactive && _addingSubtaskCrId == cr.id)
                            Padding(
                              padding: const EdgeInsets.only(top: 4),
                              child: Row(
                                children: [
                                  Expanded(
                                    child: SizedBox(
                                      height: 28,
                                      child: TextField(
                                        key: Key(
                                          'studio-card-add-subtask-input-${cr.id}',
                                        ),
                                        controller: _addSubtaskCtrl,
                                        autofocus: true,
                                        style: TextStyle(
                                          fontSize: 13.0,
                                          color: colors.foreground,
                                        ),
                                        onSubmitted: (_) => unawaited(
                                          _createSubtaskInline(cr),
                                        ),
                                        decoration: boardInputDecoration(
                                          colors,
                                          height: 28,
                                          fillColor: colors.background,
                                          hintText: 'Subtask title…',
                                          contentPadding:
                                              const EdgeInsets.symmetric(
                                                horizontal: 8,
                                                vertical: 4,
                                              ),
                                        ),
                                      ),
                                    ),
                                  ),
                                  const SizedBox(width: 4),
                                  TapSurface(
                                    key: Key(
                                      'studio-card-add-subtask-submit-${cr.id}',
                                    ),
                                    tooltip: 'Add subtask',
                                    semanticLabel: 'Add subtask',
                                    borderRadius: AppRadii.radiusXs,
                                    onTap: () =>
                                        unawaited(_createSubtaskInline(cr)),
                                    child: const Padding(
                                      padding: EdgeInsets.all(4),
                                      child: Icon(Icons.check, size: 15),
                                    ),
                                  ),
                                  TapSurface(
                                    tooltip: 'Cancel',
                                    semanticLabel: 'Cancel adding subtask',
                                    borderRadius: AppRadii.radiusXs,
                                    onTap: () {
                                      _addSubtaskCtrl.clear();
                                      setState(() => _addingSubtaskCrId = null);
                                    },
                                    child: const Padding(
                                      padding: EdgeInsets.all(4),
                                      child: Icon(Icons.close, size: 15),
                                    ),
                                  ),
                                ],
                              ),
                            )
                          else if (interactive)
                            Padding(
                              padding: const EdgeInsets.only(top: 4),
                              child: Align(
                                alignment: Alignment.centerLeft,
                                child: TapSurface(
                                  key: Key(
                                    'studio-card-add-subtask-btn-${cr.id}',
                                  ),
                                  borderRadius: AppRadii.radiusXs,
                                  onTap: () {
                                    _addSubtaskCtrl.clear();
                                    setState(() {
                                      _expandedCardIds.add(cr.id);
                                      _addingSubtaskCrId = cr.id;
                                    });
                                  },
                                  child: Padding(
                                    padding: const EdgeInsets.symmetric(
                                      horizontal: 4,
                                      vertical: 2,
                                    ),
                                    child: Row(
                                      mainAxisSize: MainAxisSize.min,
                                      children: [
                                        Icon(
                                          Icons.add,
                                          size: 12,
                                          color: colors.mutedForeground,
                                        ),
                                        const SizedBox(width: 3),
                                        Text(
                                          'Add subtask',
                                          style: TextStyle(
                                            fontSize: 12.0,
                                            color: colors.mutedForeground,
                                          ),
                                        ),
                                      ],
                                    ),
                                  ),
                                ),
                              ),
                            ),
                        ],
                      ),
                    )
                  : const SizedBox.shrink(),
            ),
        ],
      ),
    );
  }

  Widget _buildCrDragFeedback(
    BuildContext context,
    StudioChangeRequestInfo cr,
    String issueKey,
  ) {
    final colors = AppColors.of(context);
    final subtasks = cr.subtasks;
    final doneCount = subtasks.where((s) => s.status == 'completed').length;
    return Transform.translate(
      offset: const Offset(-20, -18),
      child: Material(
        color: Colors.transparent,
        child: Container(
          width: 268,
          padding: const EdgeInsets.fromLTRB(12, 10, 11, 10),
          decoration: BoxDecoration(
            color: colors.card,
            borderRadius: AppRadii.radiusMd,
            border: Border.all(color: colors.info, width: 1.5),
            boxShadow: [
              BoxShadow(
                color: colors.ambientShadow,
                blurRadius: 16,
                offset: const Offset(0, 6),
              ),
            ],
          ),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Row(
                children: [
                  Text(
                    issueKey,
                    style: AppTypography.monoStyle(
                      12.0,
                      color: colors.mutedForeground,
                    ),
                  ),
                  const SizedBox(width: 6),
                  PriorityBadge(priority: cr.priority, compact: true),
                  if (subtasks.isNotEmpty) ...[
                    const SizedBox(width: 6),
                    Text(
                      '$doneCount/${subtasks.length}',
                      style: AppTypography.monoStyle(
                        11.5,
                        color: colors.mutedForeground,
                      ),
                    ),
                  ],
                  const Spacer(),
                  AssigneeAvatar(assignee: cr.assignee, size: 18),
                ],
              ),
              const SizedBox(height: 6),
              Text(
                cr.title,
                maxLines: 2,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                  fontSize: 13.5,
                  fontWeight: FontWeight.w600,
                  height: 1.32,
                  color: colors.foregroundStrong,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  bool _canAcceptTicketDrop(
    StudioChangeRequestInfo dragged,
    StudioBoardColumnInfo col,
    List<StudioChangeRequestInfo> visibleItems,
    int cardIndex,
    ReorderDropPlacement placement,
  ) {
    if (widget.client == null) return false;
    if (dragged.id == visibleItems[cardIndex].id) return false;
    final sameColumn = _columnIdForCr(dragged) == col.id;
    if (!sameColumn) return true;
    if (col.id == 'done' || _sortMode != StudioBoardSortMode.manual) {
      return false;
    }
    final oldIdx = visibleItems.indexWhere((c) => c.id == dragged.id);
    if (oldIdx < 0) return false;
    final targetIndex = placement == ReorderDropPlacement.before
        ? cardIndex
        : cardIndex + 1;
    return targetIndex != oldIdx && targetIndex != oldIdx + 1;
  }

  Widget _buildBoardCard(
    BuildContext context,
    StudioChangeRequestInfo cr,
    String issueKey,
  ) {
    final targetCard = DragTarget<_DraggedSubtask>(
      onWillAcceptWithDetails: (details) =>
          widget.client != null && details.data.sourceCrId != cr.id,
      onAcceptWithDetails: (details) =>
          unawaited(_moveSubtask(details.data, cr.id, cr.subtasks.length)),
      builder: (context, candidateData, _) {
        final highlight = candidateData.isNotEmpty;
        return KeyedSubtree(
          key: Key('studio-cr-card-${cr.id}'),
          child: _buildCrCardBody(
            context,
            cr,
            issueKey,
            interactive: true,
            highlightSubtaskTarget: highlight,
          ),
        );
      },
    );
    if (widget.client == null) return targetCard;

    void endCrDrag() {
      _dragAutoScroll.stopDrag();
      if (mounted && _draggingCrId != null) {
        setState(() => _draggingCrId = null);
      } else {
        _draggingCrId = null;
      }
    }

    return Draggable<StudioChangeRequestInfo>(
      data: cr,
      dragAnchorStrategy: pointerDragAnchorStrategy,
      maxSimultaneousDrags: _draggingSubtaskId == null ? 1 : 0,
      onDragStarted: () {
        setState(() => _draggingCrId = cr.id);
        _dragAutoScroll.startDrag();
      },
      onDragCompleted: endCrDrag,
      onDragEnd: (_) => endCrDrag(),
      onDraggableCanceled: (_, _) => endCrDrag(),
      feedback: _buildCrDragFeedback(context, cr, issueKey),
      childWhenDragging: Opacity(opacity: 0.35, child: targetCard),
      child: targetCard,
    );
  }

  Widget _buildKanbanColumn(
    BuildContext context,
    StudioBoardColumnInfo col,
    List<StudioChangeRequestInfo> items,
    Map<String, String> keyMap,
    double width, {
    required double minHeight,
  }) {
    final colors = AppColors.of(context);
    final dotColor = _dotColorForColumn(colors, col.id);
    final isQuickAdding = _quickAddColumnId == col.id;
    final allowManualReorder =
        col.id != 'done' && _sortMode == StudioBoardSortMode.manual;
    return DragTarget<StudioChangeRequestInfo>(
      onWillAcceptWithDetails: (details) =>
          widget.client != null && _columnIdForCr(details.data) != col.id,
      onAcceptWithDetails: (details) {
        if (allowManualReorder) {
          unawaited(
            _reorderIntoColumn(details.data, col, items, items.length),
          );
        } else {
          unawaited(_onDropToColumn(details.data, col));
        }
      },
      builder: (context, candidateData, _) {
        final isHovered = candidateData.isNotEmpty;
        return AnimatedContainer(
          key: Key('studio-board-col-${col.id}'),
          duration: const Duration(milliseconds: 120),
          width: width,
          constraints: BoxConstraints(minHeight: minHeight),
          padding: const EdgeInsets.all(10),
          decoration: BoxDecoration(
            color: isHovered
                ? colors.info.withValues(alpha: 0.08)
                : colors.sidebar.withValues(alpha: 0.6),
            borderRadius: AppRadii.radiusLg,
            border: Border.all(
              color: isHovered ? colors.info : colors.hairline,
            ),
          ),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              _KanbanColumnHeader(
                col: col,
                dotColor: dotColor,
                count: items.length,
                showAiTodo:
                    widget.client != null &&
                    col.id == 'todo' &&
                    items.isNotEmpty,
                showBacklogSchedule:
                    widget.client != null &&
                    col.id == 'backlog' &&
                    items.isNotEmpty,
                canManage: widget.client != null,
                onOrchestrateTodo: () => unawaited(_orchestrateTodo()),
                onScheduleBacklog: (mode) =>
                    unawaited(_scheduleBacklogAll(mode)),
                onRename: () => unawaited(_renameColumn(col)),
                onDelete: col.isBuiltIn
                    ? null
                    : () => unawaited(_deleteColumn(col)),
              ),
              if (items.isEmpty)
                Padding(
                  padding: const EdgeInsets.symmetric(
                    vertical: 28,
                    horizontal: 8,
                  ),
                  child: Center(
                    child: Text(
                      _emptyHintForColumn(col.id),
                      textAlign: TextAlign.center,
                      style: TextStyle(
                        fontSize: 13.0,
                        color: isHovered
                            ? colors.info
                            : colors.mutedForeground.withValues(alpha: 0.72),
                      ),
                    ),
                  ),
                )
              else ...[
                for (var idx = 0; idx < items.length; idx++)
                  if (col.id == 'done')
                    Padding(
                      padding: const EdgeInsets.symmetric(vertical: 4),
                      child: _buildBoardCard(
                        context,
                        items[idx],
                        keyMap[items[idx].id] ?? 'KAN-${1 + idx}',
                      ),
                    )
                  else
                    ReorderDropTarget<StudioChangeRequestInfo>(
                      key: Key('studio-board-card-target-${col.id}-$idx'),
                      padding: const EdgeInsets.symmetric(vertical: 4),
                      canAccept: (dragged, placement) => _canAcceptTicketDrop(
                        dragged,
                        col,
                        items,
                        idx,
                        placement,
                      ),
                      onAccept: (dragged, placement) {
                        if (allowManualReorder) {
                          final targetIndex =
                              placement == ReorderDropPlacement.before
                              ? idx
                              : idx + 1;
                          unawaited(
                            _reorderIntoColumn(
                              dragged,
                              col,
                              items,
                              targetIndex,
                            ),
                          );
                        } else if (_columnIdForCr(dragged) != col.id) {
                          unawaited(_onDropToColumn(dragged, col));
                        }
                      },
                      child: _buildBoardCard(
                        context,
                        items[idx],
                        keyMap[items[idx].id] ?? 'KAN-${1 + idx}',
                      ),
                    ),
                if (widget.client != null && col.id != 'done')
                  DragTarget<StudioChangeRequestInfo>(
                    onWillAcceptWithDetails: (details) {
                      final dragged = details.data;
                      if (_columnIdForCr(dragged) != col.id) return true;
                      return allowManualReorder && dragged.id != items.last.id;
                    },
                    onAcceptWithDetails: (details) {
                      if (allowManualReorder) {
                        unawaited(
                          _reorderIntoColumn(
                            details.data,
                            col,
                            items,
                            items.length,
                          ),
                        );
                      } else if (_columnIdForCr(details.data) != col.id) {
                        unawaited(_onDropToColumn(details.data, col));
                      }
                    },
                    builder: (context, tailCandidates, _) {
                      final active = tailCandidates.isNotEmpty;
                      return SizedBox(
                        key: Key('studio-board-col-tail-${col.id}'),
                        height: 28,
                        child: active
                            ? const Align(
                                alignment: Alignment.topCenter,
                                child: ReorderInsertionIndicator(),
                              )
                            : null,
                      );
                    },
                  ),
              ],
              if (widget.client != null) ...[
                const SizedBox(height: 6),
                if (isQuickAdding)
                  Container(
                    padding: const EdgeInsets.all(8),
                    decoration: BoxDecoration(
                      color: colors.card,
                      borderRadius: BorderRadius.circular(8),
                      border: Border.all(color: colors.hairline),
                    ),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        SizedBox(
                          height: 32,
                          child: TextField(
                            key: Key('studio-board-quick-add-input-${col.id}'),
                            controller: _quickAddCtrl,
                            autofocus: true,
                            style: TextStyle(
                              fontSize: 13.5,
                              color: colors.foreground,
                            ),
                            onSubmitted: (_) => unawaited(_submitQuickAdd(col)),
                            decoration: boardInputDecoration(
                              colors,
                              height: 32,
                              fillColor: colors.background,
                              hintText: 'What needs to be done?',
                              contentPadding: const EdgeInsets.symmetric(
                                horizontal: 8,
                                vertical: 6,
                              ),
                            ),
                          ),
                        ),
                        const SizedBox(height: 6),
                        Wrap(
                          alignment: WrapAlignment.spaceBetween,
                          crossAxisAlignment: WrapCrossAlignment.center,
                          spacing: 6,
                          runSpacing: 6,
                          children: [
                            PopupMenu<String>(
                              tooltip: 'Priority',
                              borderRadius: AppRadii.radiusXs,
                              onSelected: (p) =>
                                  setState(() => _quickAddPriority = p),
                              items: [
                                for (final opt
                                    in StudioIssuePriorityOption.values)
                                  MenuItem(value: opt.id, label: opt.label),
                              ],
                              child: PriorityBadge(priority: _quickAddPriority),
                            ),
                            Row(
                              mainAxisSize: MainAxisSize.min,
                              children: [
                                TextButton(
                                  style: AppButtonStyles.compactText(context),
                                  onPressed: () {
                                    _quickAddCtrl.clear();
                                    setState(() => _quickAddColumnId = null);
                                  },
                                  child: const Text('Cancel'),
                                ),
                                const SizedBox(width: 4),
                                FilledButton(
                                  key: Key(
                                    'studio-board-quick-add-submit-${col.id}',
                                  ),
                                  style: AppButtonStyles.compactFilled(context),
                                  onPressed: () =>
                                      unawaited(_submitQuickAdd(col)),
                                  child: const Text('Add'),
                                ),
                              ],
                            ),
                          ],
                        ),
                      ],
                    ),
                  )
                else
                  TextButton.icon(
                    key: Key('studio-board-add-card-${col.id}'),
                    style: AppButtonStyles.compactText(context).copyWith(
                      alignment: Alignment.centerLeft,
                    ),
                    onPressed: () {
                      _quickAddCtrl.clear();
                      setState(() {
                        _quickAddColumnId = col.id;
                        _quickAddPriority = 'medium';
                      });
                    },
                    icon: const Icon(Icons.add, size: 15),
                    label: const Text('Add a task'),
                  ),
              ],
            ],
          ),
        );
      },
    );
  }

  Widget _buildAddColumnPanel(AppColors colors) {
    if (!_addingColumn) {
      return SizedBox(
        width: 220,
        child: Align(
          alignment: Alignment.topCenter,
          child: OutlinedButton.icon(
            key: const Key('studio-board-add-column-btn'),
            style:
                OutlinedButton.styleFrom(
                  minimumSize: const Size.fromHeight(40),
                  shape: RoundedRectangleBorder(
                    borderRadius: BorderRadius.circular(10),
                  ),
                ).copyWith(
                  foregroundColor: WidgetStateProperty.resolveWith<Color?>((
                    states,
                  ) {
                    if (states.contains(WidgetState.disabled)) {
                      return colors.mutedForeground.withValues(alpha: 0.45);
                    }
                    if (states.contains(WidgetState.hovered) ||
                        states.contains(WidgetState.pressed)) {
                      return colors.foreground;
                    }
                    return colors.mutedForeground;
                  }),
                  side: WidgetStateProperty.resolveWith<BorderSide?>((states) {
                    if (states.contains(WidgetState.hovered) ||
                        states.contains(WidgetState.pressed)) {
                      return BorderSide(color: colors.input);
                    }
                    return BorderSide(color: colors.hairline);
                  }),
                ),
            onPressed: widget.client == null
                ? null
                : () => setState(() => _addingColumn = true),
            icon: const Icon(Icons.add, size: 16),
            label: const Text('Add column'),
          ),
        ),
      );
    }
    return Container(
      width: 240,
      padding: const EdgeInsets.all(10),
      decoration: BoxDecoration(
        color: colors.muted.withValues(alpha: 0.45),
        borderRadius: BorderRadius.circular(10),
        border: Border.all(color: colors.hairline),
      ),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          SizedBox(
            height: 32,
            child: TextField(
              key: const Key('studio-board-new-column-input'),
              controller: _newColumnCtrl,
              autofocus: true,
              style: TextStyle(fontSize: 13.5, color: colors.foreground),
              onSubmitted: (_) => unawaited(_createColumn()),
              decoration: boardInputDecoration(
                colors,
                height: 32,
                fillColor: colors.background,
                hintText: 'Column name…',
                contentPadding: const EdgeInsets.symmetric(
                  horizontal: 8,
                  vertical: 6,
                ),
              ),
            ),
          ),
          const SizedBox(height: 8),
          Row(
            mainAxisAlignment: MainAxisAlignment.end,
            children: [
              TextButton(
                onPressed: () {
                  _newColumnCtrl.clear();
                  setState(() => _addingColumn = false);
                },
                child: const Text('Cancel'),
              ),
              const SizedBox(width: 6),
              FilledButton(
                key: const Key('studio-board-new-column-submit'),
                onPressed: () => unawaited(_createColumn()),
                child: const Text('Add'),
              ),
            ],
          ),
        ],
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final keyMap = _issueKeyMap;
    final filteredCrs = _changeRequests
        .where((cr) => _matchesFilters(cr, keyMap[cr.id] ?? ''))
        .toList(growable: false);
    final activeFilterCount =
        (_priorityFilter != null ? 1 : 0) +
        (_assigneeFilter != null ? 1 : 0) +
        (_repoFilter != null ? 1 : 0);
    final hasActiveFilters =
        _searchQuery.trim().isNotEmpty ||
        activeFilterCount > 0 ||
        _selectedInitiativeId != null ||
        _selectedEpicId != null;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: 8,
          runSpacing: 6,
          crossAxisAlignment: WrapCrossAlignment.center,
          alignment: WrapAlignment.spaceBetween,
          children: [
            Wrap(
              spacing: 6,
              runSpacing: 6,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                SizedBox(
                  width: 172,
                  child: SearchField(
                    fieldKey: const Key('studio-board-search-input'),
                    controller: _searchCtrl,
                    hintText: 'Search…',
                    compact: true,
                    height: AppControlSize.compact,
                    pill: false,
                    onChanged: (v) => setState(() => _searchQuery = v),
                    onClear: () => setState(() => _searchQuery = ''),
                  ),
                ),
                SizedBox(
                  width: 144,
                  child: Select<String>(
                    dropdownKey: const Key('studio-board-filter-initiative'),
                    dense: true,
                    value: _selectedInitiativeId ?? '',
                    options: [
                      SelectOption<String>(
                        value: '',
                        label: 'All initiatives',
                        leading: Icon(
                          Icons.flag_outlined,
                          size: 13,
                          color: colors.mutedForeground,
                        ),
                      ),
                      for (final ms in _initiatives)
                        SelectOption<String>(
                          value: ms.id,
                          label: ms.title,
                          leading: Icon(
                            Icons.flag_outlined,
                            size: 13,
                            color: colors.mutedForeground,
                          ),
                        ),
                    ],
                    onChanged: (v) {
                      setState(
                        () => _selectedInitiativeId = (v == null || v.isEmpty)
                            ? null
                            : v,
                      );
                      unawaited(_load());
                    },
                  ),
                ),
                if (_epics.isNotEmpty) ...[
                  SizedBox(
                    width: 136,
                    child: Select<String>(
                      dropdownKey: const Key('studio-board-filter-epic'),
                      dense: true,
                      value: _selectedEpicId ?? '',
                      options: [
                        SelectOption<String>(
                          value: '',
                          label: 'All epics',
                          leading: Icon(
                            Icons.layers_outlined,
                            size: 13,
                            color: colors.mutedForeground,
                          ),
                        ),
                        for (final epic in _epics)
                          SelectOption<String>(
                            value: epic.id,
                            label: epic.title,
                            leading: Icon(
                              Icons.layers_outlined,
                              size: 13,
                              color: colors.mutedForeground,
                            ),
                          ),
                      ],
                      onChanged: (v) {
                        setState(
                          () => _selectedEpicId = (v == null || v.isEmpty)
                              ? null
                              : v,
                        );
                        unawaited(_load());
                      },
                    ),
                  ),
                  if (_selectedEpicId != null)
                    IconButton(
                      key: const Key('studio-edit-epic-btn'),
                      tooltip: 'Edit Epic',
                      visualDensity: VisualDensity.compact,
                      constraints: const BoxConstraints.tightFor(
                        width: 28,
                        height: 28,
                      ),
                      padding: EdgeInsets.zero,
                      icon: const Icon(Icons.edit_outlined, size: 15),
                      onPressed: widget.client == null
                          ? null
                          : () {
                              final selected = _epics
                                  .where((e) => e.id == _selectedEpicId)
                                  .firstOrNull;
                              if (selected != null) {
                                unawaited(_editEpicDialog(selected));
                              }
                            },
                    ),
                ],
                SizedBox(
                  width: 136,
                  child: Select<StudioBoardSortMode>(
                    dropdownKey: const Key('studio-board-sort-select'),
                    dense: true,
                    value: _sortMode,
                    options: [
                      for (final mode in StudioBoardSortMode.values)
                        SelectOption<StudioBoardSortMode>(
                          value: mode,
                          label: mode.label,
                          leading: Icon(
                            switch (mode) {
                              StudioBoardSortMode.manual =>
                                Icons.drag_indicator,
                              StudioBoardSortMode.recentlyChanged =>
                                Icons.history,
                              StudioBoardSortMode.newest => Icons.schedule,
                              StudioBoardSortMode.oldest =>
                                Icons.history_toggle_off,
                              StudioBoardSortMode.priority =>
                                Icons.flag_outlined,
                            },
                            size: 13,
                            color: colors.mutedForeground,
                          ),
                        ),
                    ],
                    onChanged: (v) {
                      if (v != null) setState(() => _sortMode = v);
                    },
                  ),
                ),
                OutlinedButton.icon(
                  key: const Key('studio-board-filters-toggle'),
                  style: AppButtonStyles.compactOutlined(context),
                  onPressed: () => setState(() => _showFilters = !_showFilters),
                  icon: const Icon(Icons.tune, size: 14),
                  label: Text(
                    activeFilterCount > 0
                        ? 'Filters ($activeFilterCount)'
                        : 'Filters',
                  ),
                ),
              ],
            ),
            Wrap(
              spacing: 6,
              runSpacing: 6,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                Container(
                  height: AppControlSize.compact,
                  decoration: BoxDecoration(
                    color: widget.client == null
                        ? colors.primary.withValues(alpha: 0.45)
                        : colors.primary,
                    borderRadius: AppRadii.radiusMd,
                  ),
                  clipBehavior: Clip.antiAlias,
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      FilledButton.icon(
                        key: const Key('studio-new-cr-btn'),
                        style: AppButtonStyles.compactFilled(context).copyWith(
                          backgroundColor: const WidgetStatePropertyAll<Color>(
                            Colors.transparent,
                          ),
                          shape: const WidgetStatePropertyAll<OutlinedBorder>(
                            RoundedRectangleBorder(),
                          ),
                        ),
                        onPressed: widget.client == null
                            ? null
                            : () => unawaited(_newCrDialog()),
                        icon: const Icon(Icons.add, size: 14),
                        label: const Text('New Ticket'),
                      ),
                      Container(
                        width: 1,
                        height: 16,
                        color: colors.primaryForeground.withValues(alpha: 0.22),
                      ),
                      PopupMenu<_BoardCreateAction>(
                        key: const Key('studio-new-item-menu'),
                        enabled: widget.client != null,
                        tooltip: 'More create options',
                        borderRadius: BorderRadius.zero,
                        hoverColor: colors.primaryForeground.withValues(
                          alpha: 0.12,
                        ),
                        onSelected: (action) {
                          switch (action) {
                            case _BoardCreateAction.ticket:
                              unawaited(_newCrDialog());
                            case _BoardCreateAction.epic:
                              unawaited(_newEpicDialog());
                            case _BoardCreateAction.initiative:
                              unawaited(_newInitiativeDialog());
                          }
                        },
                        items: const [
                          MenuItem(
                            itemKey: Key('studio-menu-new-ticket'),
                            value: _BoardCreateAction.ticket,
                            label: 'Create Ticket',
                            icon: Icons.add,
                          ),
                          MenuItem(
                            itemKey: Key('studio-menu-new-epic'),
                            value: _BoardCreateAction.epic,
                            label: 'Create Epic',
                            icon: Icons.layers_outlined,
                          ),
                          MenuItem(
                            itemKey: Key('studio-menu-new-initiative'),
                            value: _BoardCreateAction.initiative,
                            label: 'Create Initiative',
                            icon: Icons.flag_outlined,
                          ),
                        ],
                        child: SizedBox(
                          width: 26,
                          height: AppControlSize.compact,
                          child: Icon(
                            Icons.keyboard_arrow_down,
                            size: 15,
                            color: colors.primaryForeground,
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
                Container(
                  height: AppControlSize.compact,
                  padding: const EdgeInsets.symmetric(horizontal: 2),
                  decoration: BoxDecoration(
                    color: colors.secondary,
                    borderRadius: AppRadii.radiusMd,
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      TapSurface(
                        key: const Key('studio-board-pan-toggle'),
                        tooltip: 'Hand tool (H) or hold Space + drag / middle-click drag',
                        semanticLabel: 'Hand tool',
                        borderRadius: AppRadii.radiusSm,
                        selected: _isPanModeActive,
                        selectedColor: colors.tintFill(colors.info),
                        onTap: () => setState(() {
                          _handMode = !_handMode;
                          if (!_handMode) {
                            _panning = false;
                            _lastPanPosition = null;
                          }
                        }),
                        child: SizedBox(
                          width: 26,
                          height: 26,
                          child: Center(
                            child: Icon(
                              Icons.pan_tool_outlined,
                              size: 14,
                              color: _isPanModeActive
                                  ? colors.info
                                  : colors.mutedForeground,
                            ),
                          ),
                        ),
                      ),
                      Container(
                        width: 1,
                        height: 14,
                        margin: const EdgeInsets.symmetric(horizontal: 2),
                        color: colors.hairline,
                      ),
                      TapSurface(
                        key: const Key('studio-board-zoom-out'),
                        tooltip: 'Zoom out (Cmd/Ctrl -)',
                        semanticLabel: 'Zoom out',
                        borderRadius: AppRadii.radiusSm,
                        onTap: _zoom <= _minZoom
                            ? null
                            : () => _setZoom(_zoom - _zoomStep),
                        child: SizedBox(
                          width: 24,
                          height: 26,
                          child: Center(
                            child: Icon(
                              Icons.remove,
                              size: 14,
                              color: _zoom <= _minZoom
                                  ? colors.mutedForeground.withValues(
                                      alpha: 0.4,
                                    )
                                  : colors.mutedForeground,
                            ),
                          ),
                        ),
                      ),
                      TapSurface(
                        key: const Key('studio-board-zoom-reset'),
                        tooltip: 'Reset zoom (Cmd/Ctrl 0)',
                        semanticLabel: 'Reset zoom',
                        borderRadius: AppRadii.radiusSm,
                        onTap: () => _setZoom(1.0),
                        child: SizedBox(
                          height: 26,
                          child: Center(
                            child: Padding(
                              padding: const EdgeInsets.symmetric(
                                horizontal: 6,
                              ),
                              child: Text(
                                '${(_zoom * 100).round()}%',
                                style: AppTypography.monoStyle(
                                  12.5,
                                  color: colors.foregroundStrong,
                                ),
                              ),
                            ),
                          ),
                        ),
                      ),
                      TapSurface(
                        key: const Key('studio-board-zoom-in'),
                        tooltip: 'Zoom in (Cmd/Ctrl +)',
                        semanticLabel: 'Zoom in',
                        borderRadius: AppRadii.radiusSm,
                        onTap: _zoom >= _maxZoom
                            ? null
                            : () => _setZoom(_zoom + _zoomStep),
                        child: SizedBox(
                          width: 24,
                          height: 26,
                          child: Center(
                            child: Icon(
                              Icons.add,
                              size: 14,
                              color: _zoom >= _maxZoom
                                  ? colors.mutedForeground.withValues(
                                      alpha: 0.4,
                                    )
                                  : colors.mutedForeground,
                            ),
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
                IconButton(
                  tooltip: 'Refresh board',
                  visualDensity: VisualDensity.compact,
                  padding: EdgeInsets.zero,
                  constraints: const BoxConstraints.tightFor(
                    width: AppControlSize.compact,
                    height: AppControlSize.compact,
                  ),
                  onPressed: widget.client == null || _loading
                      ? null
                      : () => unawaited(_load()),
                  icon: const Icon(Icons.refresh, size: 16),
                ),
              ],
            ),
          ],
        ),
        if (_showFilters || activeFilterCount > 0)
          Padding(
            padding: const EdgeInsets.only(top: 6),
            child: Wrap(
              spacing: 6,
              runSpacing: 6,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                SizedBox(
                  width: 156,
                  child: Select<String>(
                    dropdownKey: const Key('studio-board-filter-priority'),
                    dense: true,
                    value: _priorityFilter ?? '',
                    options: [
                      const SelectOption<String>(
                        value: '',
                        label: 'All priorities',
                      ),
                      for (final opt in StudioIssuePriorityOption.values)
                        SelectOption<String>(
                          value: opt.id,
                          label: opt.label,
                          leading: Icon(
                            priorityIcon(opt.id),
                            size: 13,
                            color: priorityColor(colors, opt.id),
                          ),
                        ),
                    ],
                    onChanged: (v) => setState(
                      () =>
                          _priorityFilter = (v == null || v.isEmpty) ? null : v,
                    ),
                  ),
                ),
                SizedBox(
                  width: 168,
                  child: Select<String>(
                    dropdownKey: const Key('studio-board-filter-assignee'),
                    dense: true,
                    value: _assigneeFilter ?? '',
                    options: [
                      const SelectOption<String>(
                        value: '',
                        label: 'All agents',
                      ),
                      const SelectOption<String>(
                        value: '__unassigned__',
                        label: 'Default (Director)',
                      ),
                      for (final agent in _availableAgents)
                        SelectOption<String>(
                          value: agent.id,
                          label: agent.label,
                        ),
                    ],
                    onChanged: (v) => setState(
                      () =>
                          _assigneeFilter = (v == null || v.isEmpty) ? null : v,
                    ),
                  ),
                ),
                if (widget.projectRepos.isNotEmpty)
                  SizedBox(
                    width: 160,
                    child: Select<String>(
                      dropdownKey: const Key('studio-board-filter-repo'),
                      dense: true,
                      value: _repoFilter ?? '',
                      options: [
                        const SelectOption<String>(
                          value: '',
                          label: 'All repos',
                        ),
                        const SelectOption<String>(
                          value: 'primary',
                          label: 'primary',
                        ),
                        for (final repo in widget.projectRepos)
                          SelectOption<String>(
                            value: repo.alias,
                            label: repo.alias,
                          ),
                      ],
                      onChanged: (v) => setState(
                        () => _repoFilter = (v == null || v.isEmpty) ? null : v,
                      ),
                    ),
                  ),
                if (hasActiveFilters)
                  TextButton(
                    key: const Key('studio-board-clear-filters-btn'),
                    style: AppButtonStyles.compactText(context),
                    onPressed: () {
                      final hadBoardScope =
                          _selectedInitiativeId != null ||
                          _selectedEpicId != null;
                      _searchCtrl.clear();
                      setState(() {
                        _searchQuery = '';
                        _priorityFilter = null;
                        _assigneeFilter = null;
                        _repoFilter = null;
                        _selectedInitiativeId = null;
                        _selectedEpicId = null;
                      });
                      if (hadBoardScope) unawaited(_load());
                    },
                    child: const Text('Clear filters'),
                  ),
              ],
            ),
          ),
        if (_error != null) ...[
          const SizedBox(height: 8),
          AppBanner(
            tone: AppTone.destructive,
            message: _error!,
            selectable: true,
            trailing: IconButton(
              tooltip: 'Dismiss error',
              visualDensity: VisualDensity.compact,
              constraints: const BoxConstraints.tightFor(width: 24, height: 24),
              padding: EdgeInsets.zero,
              icon: const Icon(Icons.close, size: 14),
              onPressed: () => setState(() => _error = null),
            ),
          ),
        ],
        const SizedBox(height: 12),
        Expanded(
          child: _loading && _changeRequests.isEmpty
              ? Center(
                  child: Text(
                    'Loading board…',
                    style: TextStyle(
                      fontSize: 13.5,
                      color: colors.mutedForeground,
                    ),
                  ),
                )
              : LayoutBuilder(
                  builder: (context, constraints) {
                    const gap = 12.0;
                    const minColWidth = 300.0;
                    const addColWidth = 240.0;
                    const scrollbarGutter = 12.0;
                    final colCount = _columns.length;
                    final totalGaps = gap * colCount;
                    final computedWidth =
                        (constraints.maxWidth -
                            scrollbarGutter -
                            totalGaps -
                            220.0) /
                        colCount;
                    final colWidth = computedWidth > minColWidth
                        ? computedWidth
                        : minColWidth;
                    final totalWidth =
                        colWidth * colCount +
                        totalGaps +
                        (_addingColumn ? addColWidth : 220.0);
                    final minColHeight = math.max(
                      (constraints.maxHeight - scrollbarGutter) / _zoom,
                      240.0,
                    );
                    final boardContent = ConstrainedBox(
                      constraints: BoxConstraints(
                        minWidth: totalWidth,
                        minHeight: minColHeight,
                      ),
                      child: Row(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          for (var i = 0; i < colCount; i++) ...[
                            if (i > 0) const SizedBox(width: gap),
                            _buildKanbanColumn(
                              context,
                              _columns[i],
                              _sortColumnItems(
                                filteredCrs
                                    .where(
                                      (cr) =>
                                          _columnIdForCr(cr) == _columns[i].id,
                                    )
                                    .toList(growable: false),
                                colId: _columns[i].id,
                              ),
                              keyMap,
                              colWidth,
                              minHeight: minColHeight,
                            ),
                          ],
                          const SizedBox(width: gap),
                          _buildAddColumnPanel(colors),
                        ],
                      ),
                    );
                    final scaledContent = Align(
                      alignment: Alignment.topLeft,
                      widthFactor: _zoom,
                      heightFactor: _zoom,
                      child: Transform.scale(
                        scale: _zoom,
                        alignment: Alignment.topLeft,
                        child: boardContent,
                      ),
                    );
                    return Listener(
                      onPointerSignal: _handlePointerSignal,
                      onPointerDown: _onMiddlePointerDown,
                      onPointerMove: _onPanPointerMove,
                      onPointerUp: _onPanPointerEnd,
                      onPointerCancel: _onPanPointerEnd,
                      child: Stack(
                        children: [
                          DragAutoScrollArea(
                            controller: _dragAutoScroll,
                            verticalController: _boardVerticalCtrl,
                            horizontalController: _boardHorizontalCtrl,
                            child: Scrollbar(
                              key: const Key('studio-board-v-scrollbar'),
                              controller: _boardVerticalCtrl,
                              thumbVisibility: true,
                              interactive: true,
                              notificationPredicate: (n) =>
                                  n.metrics.axis == Axis.vertical,
                              child: Scrollbar(
                                key: const Key('studio-board-h-scrollbar'),
                                controller: _boardHorizontalCtrl,
                                thumbVisibility: true,
                                interactive: true,
                                notificationPredicate: (n) =>
                                    n.metrics.axis == Axis.horizontal,
                                child: SingleChildScrollView(
                                  key: const Key('studio-board-v-scroll'),
                                  controller: _boardVerticalCtrl,
                                  scrollDirection: Axis.vertical,
                                  primary: false,
                                  child: SingleChildScrollView(
                                    key: const Key('studio-board-h-scroll'),
                                    controller: _boardHorizontalCtrl,
                                    scrollDirection: Axis.horizontal,
                                    primary: false,
                                    padding: const EdgeInsets.only(
                                      right: scrollbarGutter,
                                      bottom: scrollbarGutter,
                                    ),
                                    child: scaledContent,
                                  ),
                                ),
                              ),
                            ),
                          ),
                          if (_isPanModeActive)
                            Positioned.fill(
                              child: MouseRegion(
                                key: const Key('studio-board-pan-overlay'),
                                cursor: _panning
                                    ? SystemMouseCursors.grabbing
                                    : SystemMouseCursors.grab,
                                child: Listener(
                                  behavior: HitTestBehavior.opaque,
                                  onPointerDown: _onOverlayPointerDown,
                                  onPointerMove: _onPanPointerMove,
                                  onPointerUp: _onPanPointerEnd,
                                  onPointerCancel: _onPanPointerEnd,
                                  child: const SizedBox.expand(),
                                ),
                              ),
                            ),
                        ],
                      ),
                    );
                  },
                ),
        ),
      ],
    );
  }
}
