import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../api/studio_api_client.dart';
import '../../theme/app_theme.dart';
import '../../ui/widgets/form_dialog.dart';
import '../../ui/widgets/search_field.dart';
import '../../ui/widgets/shells.dart';
import '../../ui/widgets/tap_surface.dart';

Future<void> showStudioHistoryDocumentDialog(
  BuildContext context, {
  required StudioApiClient client,
  required String projectId,
  required String issueKey,
}) {
  return showDialog<void>(
    context: context,
    builder: (_) => _StudioHistoryDocumentDialog(
      client: client,
      projectId: projectId,
      issueKey: issueKey,
    ),
  );
}

class _StudioHistoryDocumentDialog extends StatefulWidget {
  const _StudioHistoryDocumentDialog({
    required this.client,
    required this.projectId,
    required this.issueKey,
  });

  final StudioApiClient client;
  final String projectId;
  final String issueKey;

  @override
  State<_StudioHistoryDocumentDialog> createState() =>
      _StudioHistoryDocumentDialogState();
}

class _StudioHistoryDocumentDialogState
    extends State<_StudioHistoryDocumentDialog> {
  StudioHistoryDocumentInfo? _doc;
  String? _error;
  bool _loading = true;

  @override
  void initState() {
    super.initState();
    unawaited(_load());
  }

  Future<void> _load() async {
    try {
      final doc = await widget.client.getHistoryDocument(
        widget.projectId,
        widget.issueKey,
      );
      if (!mounted) return;
      setState(() {
        _doc = doc;
        _loading = false;
      });
    } catch (err) {
      if (!mounted) return;
      setState(() {
        _error = err.toString();
        _loading = false;
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final doc = _doc;
    return FormDialog(
      key: const Key('studio-history-doc-dialog'),
      title: doc == null
          ? 'Ticket History: ${widget.issueKey}'
          : '${doc.issueKey}: ${doc.title}',
      subtitle: doc == null ? null : 'Status: ${doc.status}',
      maxWidth: 820,
      body: SizedBox(
        height: 460,
        child: _loading
            ? const Center(child: CircularProgressIndicator())
            : _error != null
            ? SelectableText(
                _error!,
                style: AppTypography.monoStyle(
                  13.0,
                  color: colors.toneTextColor(AppTone.destructive),
                ),
              )
            : Container(
                width: double.infinity,
                padding: const EdgeInsets.all(12),
                decoration: BoxDecoration(
                  color: colors.surfaceElevated,
                  borderRadius: AppRadii.radiusMd,
                  border: Border.all(color: colors.hairline),
                ),
                child: SingleChildScrollView(
                  child: SelectableText(
                    doc?.content ?? '',
                    style: AppTypography.monoStyle(
                      12.5,
                      color: colors.foreground,
                    ),
                  ),
                ),
              ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Close'),
        ),
      ],
    );
  }
}

class StudioHistorySearchDialog extends StatefulWidget {
  const StudioHistorySearchDialog({
    super.key,
    required this.client,
    required this.projectId,
  });

  final StudioApiClient client;
  final String projectId;

  @override
  State<StudioHistorySearchDialog> createState() =>
      _StudioHistorySearchDialogState();
}

class _StudioHistorySearchDialogState extends State<StudioHistorySearchDialog> {
  final TextEditingController _ctrl = TextEditingController();
  Timer? _debounce;
  String _status = 'all';
  List<StudioHistorySearchHitInfo> _hits = const [];
  bool _loading = false;
  String? _error;

  @override
  void dispose() {
    _debounce?.cancel();
    _ctrl.dispose();
    super.dispose();
  }

  void _scheduleSearch() {
    _debounce?.cancel();
    final q = _ctrl.text.trim();
    if (q.isEmpty) {
      setState(() {
        _hits = const [];
        _error = null;
        _loading = false;
      });
      return;
    }
    _debounce = Timer(const Duration(milliseconds: 220), () {
      unawaited(_runSearch(q));
    });
  }

  Future<void> _runSearch(String query) async {
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      final hits = await widget.client.searchHistory(
        widget.projectId,
        query,
        status: _status == 'all' ? null : _status,
        limit: 30,
      );
      if (!mounted || _ctrl.text.trim() != query) return;
      setState(() {
        _hits = hits;
        _loading = false;
      });
    } catch (err) {
      if (!mounted) return;
      setState(() {
        _error = err.toString();
        _loading = false;
      });
    }
  }

  String _formatDate(int ms) {
    if (ms <= 0) return '';
    final dt = DateTime.fromMillisecondsSinceEpoch(ms);
    String two(int n) => n.toString().padLeft(2, '0');
    return '${dt.year}-${two(dt.month)}-${two(dt.day)} ${two(dt.hour)}:${two(dt.minute)}';
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    Widget statusChip(String value, String label) {
      final selected = _status == value;
      return TapSurface(
        key: Key('studio-history-status-$value'),
        borderRadius: AppRadii.radiusSm,
        color: selected ? colors.secondary : Colors.transparent,
        onTap: () {
          setState(() => _status = value);
          _scheduleSearch();
        },
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
          decoration: BoxDecoration(
            borderRadius: AppRadii.radiusSm,
            border: Border.all(
              color: selected ? colors.border : Colors.transparent,
            ),
          ),
          child: Text(
            label,
            style: TextStyle(
              fontSize: 12.5,
              fontWeight: selected ? FontWeight.w600 : FontWeight.w500,
              color: selected
                  ? colors.foregroundStrong
                  : colors.mutedForeground,
            ),
          ),
        ),
      );
    }

    return DialogShell(
      key: const Key('studio-history-search-dialog'),
      title: 'Search ticket history',
      icon: Icons.history,
      maxWidth: 680,
      maxHeight: 560,
      child: Padding(
        padding: const EdgeInsets.all(14),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            SearchField(
              fieldKey: const Key('studio-history-search-input'),
              controller: _ctrl,
              hintText: 'Search ticket summaries and logs…',
              autofocus: true,
              onChanged: (_) => _scheduleSearch(),
              onClear: () {
                _debounce?.cancel();
                setState(() {
                  _hits = const [];
                  _error = null;
                  _loading = false;
                });
              },
            ),
            const SizedBox(height: 8),
            Row(
              children: [
                statusChip('all', 'All'),
                const SizedBox(width: 4),
                statusChip('applied', 'Applied'),
                const SizedBox(width: 4),
                statusChip('cancelled', 'Cancelled'),
              ],
            ),
            const SizedBox(height: 10),
            Expanded(
              child: _loading
                  ? const Center(child: CircularProgressIndicator())
                  : _error != null
                  ? SelectableText(
                      _error!,
                      style: TextStyle(
                        fontSize: 13.0,
                        color: colors.toneTextColor(AppTone.destructive),
                      ),
                    )
                  : _ctrl.text.trim().isEmpty
                  ? Center(
                      child: Text(
                        'Enter a search term to query saved summaries and logs.',
                        style: TextStyle(
                          fontSize: 13.0,
                          color: colors.mutedForeground,
                        ),
                      ),
                    )
                  : _hits.isEmpty
                  ? Center(
                      child: Text(
                        'No matching history entries.',
                        style: TextStyle(
                          fontSize: 13.0,
                          color: colors.mutedForeground,
                        ),
                      ),
                    )
                  : ListView.separated(
                      itemCount: _hits.length,
                      separatorBuilder: (_, _) =>
                          Divider(height: 1, color: colors.hairline),
                      itemBuilder: (context, index) {
                        final hit = _hits[index];
                        final isLog = hit.source == 'log';
                        return TapSurface(
                          key: Key('studio-history-hit-$index'),
                          borderRadius: AppRadii.radiusMd,
                          onTap: () => unawaited(
                            showStudioHistoryDocumentDialog(
                              context,
                              client: widget.client,
                              projectId: widget.projectId,
                              issueKey: hit.issueKey,
                            ),
                          ),
                          child: Padding(
                            padding: const EdgeInsets.symmetric(
                              horizontal: 10,
                              vertical: 8,
                            ),
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Row(
                                  children: [
                                    Text(
                                      hit.issueKey,
                                      style: AppTypography.monoStyle(
                                        12.5,
                                        color: colors.foregroundStrong,
                                      ),
                                    ),
                                    const SizedBox(width: 6),
                                    Expanded(
                                      child: Text(
                                        hit.title,
                                        maxLines: 1,
                                        overflow: TextOverflow.ellipsis,
                                        style: TextStyle(
                                          fontSize: 13.0,
                                          fontWeight: FontWeight.w500,
                                          color: colors.foreground,
                                        ),
                                      ),
                                    ),
                                    const SizedBox(width: 6),
                                    Container(
                                      padding: const EdgeInsets.symmetric(
                                        horizontal: 5,
                                        vertical: 1,
                                      ),
                                      decoration: BoxDecoration(
                                        color: colors.secondary,
                                        borderRadius: BorderRadius.circular(4),
                                      ),
                                      child: Text(
                                        isLog
                                            ? (hit.level ?? 'log')
                                            : 'summary',
                                        style: AppTypography.monoStyle(
                                          12.0,
                                          color: colors.mutedForeground,
                                        ),
                                      ),
                                    ),
                                  ],
                                ),
                                if (hit.snippet.isNotEmpty) ...[
                                  const SizedBox(height: 3),
                                  Text(
                                    hit.snippet,
                                    maxLines: 2,
                                    overflow: TextOverflow.ellipsis,
                                    style: TextStyle(
                                      fontSize: 12.5,
                                      color: colors.mutedForeground,
                                    ),
                                  ),
                                ],
                                const SizedBox(height: 2),
                                Text(
                                  '${hit.status} · ${_formatDate(hit.timestampMs)}',
                                  style: TextStyle(
                                    fontSize: 12.0,
                                    color: colors.mutedForeground,
                                  ),
                                ),
                              ],
                            ),
                          ),
                        );
                      },
                    ),
            ),
          ],
        ),
      ),
    );
  }
}
