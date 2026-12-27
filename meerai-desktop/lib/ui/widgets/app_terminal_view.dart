import 'dart:async';
import 'dart:convert';

import 'package:material_ui/material_ui.dart';
import 'package:path/path.dart' as p;
import 'package:xterm/xterm.dart';

import '../../bridge/rust_bridge.dart';
import '../../theme/app_theme.dart';

class AppTerminalView extends StatefulWidget {
  const AppTerminalView({
    super.key,
    required this.workingDirectory,
    this.bridge,
    this.autofocus = true,
  });

  final String workingDirectory;
  final MeeraiRustBridge? bridge;
  final bool autofocus;

  @override
  State<AppTerminalView> createState() => AppTerminalViewState();
}

class _TerminalStringSink implements Sink<String> {
  _TerminalStringSink(this._onChunk);

  final void Function(String) _onChunk;

  @override
  void add(String data) {
    if (data.isNotEmpty) {
      _onChunk(data);
    }
  }

  @override
  void close() {}
}

class AppTerminalViewState extends State<AppTerminalView> {
  static const int _minPollMs = 16;
  static const int _maxPollMs = 250;

  late final Terminal _terminal = Terminal(maxLines: 5000);
  late final TerminalController _termCtrl = TerminalController();
  final FocusNode _focusNode = FocusNode();
  late final MeeraiRustBridge _bridge =
      widget.bridge ?? MeeraiRustBridge.instance;

  Timer? _pollTimer;
  ByteConversionSink? _utf8Decoder;
  int? _ptyId;
  int _idlePolls = 0;
  bool _tickerEnabled = true;
  String _shellName = '';
  String _resolvedCwd = '';
  bool _exited = false;
  int? _exitCode;
  String? _error;

  @override
  void initState() {
    super.initState();
    _terminal.onOutput = _handleOutput;
    _terminal.onResize = _handleResize;
    _startShell();
    if (widget.autofocus) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) _focusNode.requestFocus();
      });
    }
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final enabled = TickerMode.valuesOf(context).enabled;
    if (enabled != _tickerEnabled) {
      _tickerEnabled = enabled;
      if (_tickerEnabled && _ptyId != null && !_exited) {
        _idlePolls = 0;
        _drainOutput();
      } else if (!_tickerEnabled) {
        _pollTimer?.cancel();
        _pollTimer = null;
      }
    }
  }

  @override
  void dispose() {
    _pollTimer?.cancel();
    _closeDecoder();
    _closePty();
    _focusNode.dispose();
    _termCtrl.dispose();
    super.dispose();
  }

  void _closeDecoder() {
    final decoder = _utf8Decoder;
    _utf8Decoder = null;
    decoder?.close();
  }

  void _closePty() {
    final id = _ptyId;
    _ptyId = null;
    if (id != null) {
      _bridge.ptyClose(id);
    }
  }

  PtyForegroundProcess checkForegroundProcess() {
    final id = _ptyId;
    if (id == null || _exited || !mounted) {
      return PtyForegroundProcess.idle;
    }
    return _bridge.ptyForegroundProcess(id);
  }

  void _scheduleNextPoll() {
    _pollTimer?.cancel();
    _pollTimer = null;
    if (!mounted || _ptyId == null || _exited || !_tickerEnabled) return;
    final delayMs = _idlePolls == 0
        ? _minPollMs
        : (_minPollMs << _idlePolls.clamp(0, 4)).clamp(_minPollMs, _maxPollMs);
    _pollTimer = Timer(Duration(milliseconds: delayMs), _drainOutput);
  }

  void _startShell() {
    _pollTimer?.cancel();
    _pollTimer = null;
    _closeDecoder();
    _closePty();
    if (!_bridge.isPtySupported) {
      setState(() {
        _error = 'Interactive terminal requires the rebuilt native bridge.';
        _exited = true;
      });
      return;
    }
    try {
      final result = _bridge.ptySpawn(
        cwd: widget.workingDirectory,
        cols: _terminal.viewWidth > 0 ? _terminal.viewWidth : 80,
        rows: _terminal.viewHeight > 0 ? _terminal.viewHeight : 24,
      );
      if (result == null) {
        setState(() {
          _error = 'Could not start shell session.';
          _exited = true;
        });
        return;
      }
      _ptyId = result.id;
      _idlePolls = 0;
      _utf8Decoder = const Utf8Decoder(allowMalformed: true)
          .startChunkedConversion(
            _TerminalStringSink((text) {
              if (mounted) _terminal.write(text);
            }),
          );
      setState(() {
        _shellName = result.shell.isEmpty ? 'shell' : p.basename(result.shell);
        _resolvedCwd = result.cwd;
        _exited = false;
        _exitCode = null;
        _error = null;
      });
      _scheduleNextPoll();
    } catch (err) {
      if (!mounted) return;
      setState(() {
        _error = err.toString();
        _exited = true;
      });
    }
  }

  void _handleOutput(String data) {
    final id = _ptyId;
    if (id == null || _exited) return;
    try {
      _bridge.ptyWrite(id, utf8.encode(data));
      _idlePolls = 0;
      if (_tickerEnabled) {
        _scheduleNextPoll();
      }
    } catch (_) {}
  }

  void _handleResize(int width, int height, int pixelWidth, int pixelHeight) {
    final id = _ptyId;
    if (id == null || _exited) return;
    try {
      _bridge.ptyResize(id, cols: width, rows: height);
    } catch (_) {}
  }

  void _drainOutput() {
    final id = _ptyId;
    if (id == null || !mounted || !_tickerEnabled) return;
    try {
      final chunk = _bridge.ptyRead(id);
      if (chunk.bytes.isNotEmpty) {
        _idlePolls = 0;
        final decoder = _utf8Decoder;
        if (decoder != null) {
          decoder.add(chunk.bytes);
        } else {
          _terminal.write(utf8.decode(chunk.bytes, allowMalformed: true));
        }
      } else {
        _idlePolls = (_idlePolls + 1).clamp(0, 8);
      }
      if (chunk.exited && !_exited) {
        _pollTimer?.cancel();
        _pollTimer = null;
        _closeDecoder();
        _terminal.write(
          '\r\n[Process exited${chunk.exitCode != null ? " (${chunk.exitCode})" : ""}]\r\n',
        );
        setState(() {
          _exited = true;
          _exitCode = chunk.exitCode;
        });
        return;
      }
      _scheduleNextPoll();
    } catch (err) {
      _pollTimer?.cancel();
      _pollTimer = null;
      _closeDecoder();
      if (mounted) {
        setState(() {
          _exited = true;
          _error = err.toString();
        });
      }
    }
  }

  TerminalTheme _terminalTheme(AppColors colors) {
    return TerminalTheme(
      cursor: colors.codeStageForeground,
      selection: colors.activeAccent.withValues(alpha: 0.35),
      foreground: colors.codeStageForeground,
      background: colors.codeStage,
      black: const Color(0xFF18181B),
      red: const Color(0xFFF87171),
      green: const Color(0xFF4ADE80),
      yellow: const Color(0xFFFBBF24),
      blue: const Color(0xFF60A5FA),
      magenta: const Color(0xFFC084FC),
      cyan: const Color(0xFF22D3EE),
      white: const Color(0xFFE4E4E7),
      brightBlack: const Color(0xFF71717A),
      brightRed: const Color(0xFFFCA5A5),
      brightGreen: const Color(0xFF86EFAC),
      brightYellow: const Color(0xFFFDE68A),
      brightBlue: const Color(0xFF93C5FD),
      brightMagenta: const Color(0xFFD8B4FE),
      brightCyan: const Color(0xFF67E8F9),
      brightWhite: const Color(0xFFFAFAFA),
      searchHitBackground: const Color(0x66FBBF24),
      searchHitBackgroundCurrent: const Color(0xAAF59E0B),
      searchHitForeground: const Color(0xFF09090B),
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final cwdLabel = _resolvedCwd.isEmpty
        ? widget.workingDirectory
        : _resolvedCwd;
    final shortCwd = cwdLabel.isEmpty ? '~' : p.basename(cwdLabel);

    return ColoredBox(
      color: colors.codeStage,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Container(
            height: 30,
            padding: const EdgeInsets.symmetric(horizontal: 10),
            decoration: BoxDecoration(
              color: colors.sidebar,
              border: Border(bottom: BorderSide(color: colors.hairline)),
            ),
            child: Row(
              children: [
                Icon(
                  Icons.terminal,
                  size: 13.5,
                  color: colors.mutedForeground,
                ),
                const SizedBox(width: 6),
                Expanded(
                  child: Tooltip(
                    message: cwdLabel,
                    child: Text(
                      _shellName.isEmpty ? shortCwd : '$_shellName · $shortCwd',
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: AppTypography.monoStyle(
                        12.5,
                        color: colors.mutedForeground,
                        height: 1.2,
                      ),
                    ),
                  ),
                ),
                if (_exited) ...[
                  if (_exitCode != null)
                    Padding(
                      padding: const EdgeInsets.only(right: 6),
                      child: Text(
                        'exit $_exitCode',
                        style: AppTypography.monoStyle(
                          12.0,
                          color: colors.mutedForeground,
                          height: 1.1,
                        ),
                      ),
                    ),
                  TextButton.icon(
                    style: AppButtonStyles.compactText(context),
                    onPressed: _startShell,
                    icon: const Icon(Icons.refresh, size: 13),
                    label: const Text('Restart'),
                  ),
                ],
              ],
            ),
          ),
          if (_error != null)
            Padding(
              padding: const EdgeInsets.all(12),
              child: Text(
                _error!,
                style: AppTypography.monoStyle(
                  13.0,
                  color: colors.destructive,
                ),
              ),
            )
          else
            Expanded(
              child: TerminalView(
                _terminal,
                controller: _termCtrl,
                focusNode: _focusNode,
                autofocus: widget.autofocus,
                alwaysShowCursor: true,
                cursorType: TerminalCursorType.block,
                onTapUp: (_, _) => _focusNode.requestFocus(),
                backgroundOpacity: 1.0,
                padding: const EdgeInsets.all(10),
                theme: _terminalTheme(colors),
                textStyle: TerminalStyle(
                  fontFamily: AppTypography.monoFamily,
                  fontFamilyFallback: AppTypography.monoFallback,
                  fontSize: 13.5,
                  height: 1.32,
                ),
              ),
            ),
        ],
      ),
    );
  }
}
