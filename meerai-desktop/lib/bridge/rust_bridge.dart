import 'dart:collection';
import 'dart:convert';
import 'dart:ffi';
import 'dart:io';

import 'package:path/path.dart' as p;

final class _BridgeBuf extends Struct {
  external Pointer<Uint8> ptr;

  @Size()
  external int len;

  @Size()
  external int cap;

  @Bool()
  external bool isErr;
}

typedef _AllocNative = Pointer<Uint8> Function(Size len);
typedef _AllocDart = Pointer<Uint8> Function(int len);

typedef _FreeInputNative = Void Function(Pointer<Uint8> ptr, Size len);
typedef _FreeInputDart = void Function(Pointer<Uint8> ptr, int len);

typedef _FreeBufNative = Void Function(_BridgeBuf buf);
typedef _FreeBufDart = void Function(_BridgeBuf buf);

typedef _ZeroArgNative = _BridgeBuf Function();
typedef _ZeroArgDart = _BridgeBuf Function();

typedef _OneArgNative = _BridgeBuf Function(Pointer<Uint8> ptr, Size len);
typedef _OneArgDart = _BridgeBuf Function(Pointer<Uint8> ptr, int len);

typedef _TwoArgNative = _BridgeBuf Function(
  Pointer<Uint8> aPtr,
  Size aLen,
  Pointer<Uint8> bPtr,
  Size bLen,
);
typedef _TwoArgDart = _BridgeBuf Function(
  Pointer<Uint8> aPtr,
  int aLen,
  Pointer<Uint8> bPtr,
  int bLen,
);

typedef _PtySpawnNative = _BridgeBuf Function(
  Pointer<Uint8> cwdPtr,
  Size cwdLen,
  Uint16 cols,
  Uint16 rows,
);
typedef _PtySpawnDart = _BridgeBuf Function(
  Pointer<Uint8> cwdPtr,
  int cwdLen,
  int cols,
  int rows,
);

typedef _PtyIdNative = _BridgeBuf Function(Uint64 id);
typedef _PtyIdDart = _BridgeBuf Function(int id);

typedef _PtyWriteNative = _BridgeBuf Function(
  Uint64 id,
  Pointer<Uint8> ptr,
  Size len,
);
typedef _PtyWriteDart = _BridgeBuf Function(
  int id,
  Pointer<Uint8> ptr,
  int len,
);

typedef _PtyResizeNative = _BridgeBuf Function(
  Uint64 id,
  Uint16 cols,
  Uint16 rows,
);
typedef _PtyResizeDart = _BridgeBuf Function(
  int id,
  int cols,
  int rows,
);

class PtySpawnResult {
  const PtySpawnResult({
    required this.id,
    required this.shell,
    required this.cwd,
  });

  final int id;
  final String shell;
  final String cwd;
}

class PtyReadResult {
  const PtyReadResult({
    this.bytes = const [],
    this.exited = false,
    this.exitCode,
  });

  final List<int> bytes;
  final bool exited;
  final int? exitCode;
}

class PtyForegroundProcess {
  const PtyForegroundProcess({
    this.pid,
    required this.running,
    this.command,
  });

  static const PtyForegroundProcess idle = PtyForegroundProcess(
    running: false,
  );

  final int? pid;
  final bool running;
  final String? command;
}

class BridgeException implements Exception {
  const BridgeException(this.message);
  final String message;

  @override
  String toString() => 'BridgeException: $message';
}

class MeeraiRustBridge {
  MeeraiRustBridge._(this._native, {this._loadError});

  static MeeraiRustBridge? _instance;

  static MeeraiRustBridge get instance => _instance ??= open();

  static MeeraiRustBridge open({String? libraryPath}) {
    final candidates = _candidatePaths(libraryPath);
    final errors = <String>[];
    for (final candidate in candidates) {
      if (!File(candidate).existsSync()) continue;
      try {
        final lib = DynamicLibrary.open(candidate);
        return MeeraiRustBridge._(_NativeBindings.fromLibrary(lib));
      } catch (err) {
        errors.add('$candidate: $err');
        continue;
      }
    }
    final errorMessage = errors.isNotEmpty
        ? 'Failed to load native bridge library (${errors.join('; ')})'
        : 'Native bridge library not found (searched: ${candidates.join(', ')})';
    stderr.writeln('[meerai-bridge] $errorMessage');
    return MeeraiRustBridge._(null, loadError: errorMessage);
  }

  final _NativeBindings? _native;
  final String? _loadError;
  static const int _maxMarkdownCacheEntries = 256;
  final LinkedHashMap<String, Map<String, dynamic>> _markdownCache =
      LinkedHashMap<String, Map<String, dynamic>>();

  bool get isNativeLoaded => _native != null;

  bool get isPtySupported => _native?.pty != null;

  String? get loadError => _loadError;

  PtySpawnResult? ptySpawn({
    required String cwd,
    int cols = 80,
    int rows = 24,
  }) {
    final native = _native;
    if (native == null || native.pty == null) return null;
    final raw = native.callPtySpawn(cwd, cols, rows);
    final decoded = _decodeJsonMap(raw, 'ptySpawn');
    final id = (decoded['id'] as num?)?.toInt();
    if (id == null) return null;
    return PtySpawnResult(
      id: id,
      shell: decoded['shell']?.toString() ?? '',
      cwd: decoded['cwd']?.toString() ?? cwd,
    );
  }

  PtyReadResult ptyRead(int id) {
    final native = _native;
    if (native == null || native.pty == null) {
      return const PtyReadResult(exited: true);
    }
    final raw = native.callPtyRead(id);
    final decoded = _decodeJsonMap(raw, 'ptyRead');
    final b64 = decoded['data']?.toString() ?? '';
    final bytes = b64.isEmpty ? const <int>[] : base64Decode(b64);
    return PtyReadResult(
      bytes: bytes,
      exited: decoded['exited'] == true,
      exitCode: (decoded['exitCode'] as num?)?.toInt(),
    );
  }

  void ptyWrite(int id, List<int> bytes) {
    final native = _native;
    if (native == null || native.pty == null) return;
    native.callPtyWrite(id, bytes);
  }

  void ptyResize(int id, {required int cols, required int rows}) {
    final native = _native;
    if (native == null || native.pty == null) return;
    native.callPtyResize(id, cols, rows);
  }

  void ptyClose(int id) {
    final native = _native;
    if (native == null || native.pty == null) return;
    try {
      native.callPtyClose(id);
    } catch (_) {}
  }

  PtyForegroundProcess ptyForegroundProcess(int id) {
    final native = _native;
    if (native == null || native.pty == null) {
      return PtyForegroundProcess.idle;
    }
    try {
      final raw = native.callPtyForegroundProcess(id);
      if (raw == null) return PtyForegroundProcess.idle;
      final decoded = _decodeJsonMap(raw, 'ptyForegroundProcess');
      final cmd = decoded['command']?.toString().trim();
      return PtyForegroundProcess(
        pid: (decoded['pid'] as num?)?.toInt(),
        running: decoded['running'] == true,
        command: (cmd == null || cmd.isEmpty) ? null : cmd,
      );
    } catch (_) {
      return PtyForegroundProcess.idle;
    }
  }

  static String get _libFilename {
    if (Platform.isMacOS) return 'libmeerai_desktop_bridge.dylib';
    if (Platform.isWindows) return 'meerai_desktop_bridge.dll';
    return 'libmeerai_desktop_bridge.so';
  }

  static List<String> _candidatePaths(String? explicitPath) {
    final out = <String>[];
    if (explicitPath != null && explicitPath.isNotEmpty) {
      out.add(explicitPath);
    }
    final envPath = Platform.environment['MEERAI_BRIDGE_LIB'];
    if (envPath != null && envPath.isNotEmpty) {
      out.add(envPath);
    }
    final name = _libFilename;
    final exeDir = p.dirname(Platform.resolvedExecutable);
    out.add(p.join(exeDir, name));
    if (Platform.isMacOS) {
      out.add(p.normalize(p.join(exeDir, '..', 'Frameworks', name)));
    }
    out.add(p.join(exeDir, 'lib', name));
    final cwd = Directory.current.path;
    for (final root in [cwd, p.join(cwd, 'meerai-desktop')]) {
      out.add(p.join(root, 'rust', 'target', 'release', name));
      out.add(p.join(root, 'rust', 'target', 'debug', name));
    }
    return out;
  }

  Map<String, dynamic> renderMarkdownTree(String source) {
    final native = _native;
    if (native == null) {
      return {
        'blocks': [
          {'kind': 'paragraph', 'text': source},
        ],
      };
    }
    final cached = _markdownCache.remove(source);
    if (cached != null) {
      _markdownCache[source] = cached;
      return cached;
    }
    final raw = native.callOne(native.markdownRenderTree, source);
    final decoded = jsonDecode(raw) as Map<String, dynamic>;
    if (_markdownCache.length >= _maxMarkdownCacheEntries) {
      _markdownCache.remove(_markdownCache.keys.first);
    }
    _markdownCache[source] = decoded;
    return decoded;
  }

  dynamic highlightCode(String lang, String code) {
    final native = _native;
    if (native == null) {
      return [
        [
          {'text': code, 'kind': 'plain'},
        ],
      ];
    }
    final raw = native.callTwo(native.highlightCode, lang, code);
    return jsonDecode(raw);
  }

  Map<String, dynamic> _decodeJsonMap(String raw, String context) {
    final dynamic decoded;
    try {
      decoded = jsonDecode(raw);
    } on FormatException catch (err) {
      throw BridgeException('$context returned invalid JSON: ${err.message}');
    }
    if (decoded is Map<String, dynamic>) return decoded;
    if (decoded is Map) return Map<String, dynamic>.from(decoded);
    throw BridgeException('$context expected a JSON object');
  }

  List<Map<String, dynamic>> _decodeJsonMapList(String raw) {
    final decoded = jsonDecode(raw);
    if (decoded is! List) return const [];
    return decoded
        .whereType<Map>()
        .map((e) => Map<String, dynamic>.from(e))
        .toList(growable: false);
  }

  List<Map<String, dynamic>> listCommands() {
    final native = _native;
    if (native == null) return const [];
    return _decodeJsonMapList(native.callZero(native.listCommands));
  }

  Map<String, dynamic>? parseSlashCommand(String input) {
    final native = _native;
    if (native == null) return null;
    final decoded = jsonDecode(native.callOne(native.parseSlashCommand, input));
    if (decoded is Map) return Map<String, dynamic>.from(decoded);
    return null;
  }

  List<Map<String, dynamic>> completeCommand(String prefix) {
    final native = _native;
    if (native == null) return const [];
    return _decodeJsonMapList(native.callOne(native.completeCommand, prefix));
  }

  Map<String, dynamic> validateProtocolJson(String kind, String rawJson) {
    final native = _native;
    if (native == null) {
      return _decodeJsonMap(rawJson, 'validateProtocolJson($kind)');
    }
    final canonical = native.callTwo(
      native.validateProtocolJson,
      kind,
      rawJson,
    );
    return _decodeJsonMap(canonical, 'validateProtocolJson($kind)');
  }
}

class _PtyBindings {
  const _PtyBindings({
    required this.spawn,
    required this.read,
    required this.write,
    required this.resize,
    required this.close,
    this.foregroundProcess,
  });

  final _PtySpawnDart spawn;
  final _PtyIdDart read;
  final _PtyWriteDart write;
  final _PtyResizeDart resize;
  final _PtyIdDart close;
  final _PtyIdDart? foregroundProcess;

  static _PtyBindings? tryLoad(DynamicLibrary lib) {
    const symbols = [
      'meerai_pty_spawn',
      'meerai_pty_read',
      'meerai_pty_write',
      'meerai_pty_resize',
      'meerai_pty_close',
    ];
    for (final sym in symbols) {
      if (!lib.providesSymbol(sym)) return null;
    }
    return _PtyBindings(
      spawn: lib.lookupFunction<_PtySpawnNative, _PtySpawnDart>(
        'meerai_pty_spawn',
      ),
      read: lib.lookupFunction<_PtyIdNative, _PtyIdDart>('meerai_pty_read'),
      write: lib.lookupFunction<_PtyWriteNative, _PtyWriteDart>(
        'meerai_pty_write',
      ),
      resize: lib.lookupFunction<_PtyResizeNative, _PtyResizeDart>(
        'meerai_pty_resize',
      ),
      close: lib.lookupFunction<_PtyIdNative, _PtyIdDart>('meerai_pty_close'),
      foregroundProcess: lib.providesSymbol('meerai_pty_foreground_process')
          ? lib.lookupFunction<_PtyIdNative, _PtyIdDart>(
              'meerai_pty_foreground_process',
            )
          : null,
    );
  }
}

class _NativeBindings {
  _NativeBindings({
    required this.alloc,
    required this.freeInput,
    required this.freeBuf,
    required this.markdownRenderTree,
    required this.highlightCode,
    required this.listCommands,
    required this.parseSlashCommand,
    required this.completeCommand,
    required this.validateProtocolJson,
    this.pty,
  });

  factory _NativeBindings.fromLibrary(DynamicLibrary lib) {
    return _NativeBindings(
      alloc: lib.lookupFunction<_AllocNative, _AllocDart>('meerai_bridge_alloc'),
      freeInput: lib.lookupFunction<_FreeInputNative, _FreeInputDart>(
        'meerai_bridge_free_input',
      ),
      freeBuf: lib.lookupFunction<_FreeBufNative, _FreeBufDart>(
        'meerai_bridge_free_buf',
      ),
      markdownRenderTree: lib.lookupFunction<_OneArgNative, _OneArgDart>(
        'meerai_markdown_render_tree',
      ),
      highlightCode: lib.lookupFunction<_TwoArgNative, _TwoArgDart>(
        'meerai_highlight_code',
      ),
      listCommands: lib.lookupFunction<_ZeroArgNative, _ZeroArgDart>(
        'meerai_list_commands',
      ),
      parseSlashCommand: lib.lookupFunction<_OneArgNative, _OneArgDart>(
        'meerai_parse_slash_command',
      ),
      completeCommand: lib.lookupFunction<_OneArgNative, _OneArgDart>(
        'meerai_complete_command',
      ),
      validateProtocolJson: lib.lookupFunction<_TwoArgNative, _TwoArgDart>(
        'meerai_validate_protocol_json',
      ),
      pty: _PtyBindings.tryLoad(lib),
    );
  }

  final _AllocDart alloc;
  final _FreeInputDart freeInput;
  final _FreeBufDart freeBuf;
  final _OneArgDart markdownRenderTree;
  final _TwoArgDart highlightCode;
  final _ZeroArgDart listCommands;
  final _OneArgDart parseSlashCommand;
  final _OneArgDart completeCommand;
  final _TwoArgDart validateProtocolJson;
  final _PtyBindings? pty;

  T _withNativeBytes<T>(
    List<int> bytes,
    T Function(Pointer<Uint8> ptr, int len) body,
  ) {
    final ptr = alloc(bytes.length);
    if (ptr == nullptr) {
      throw const BridgeException('native allocation failed');
    }
    try {
      if (bytes.isNotEmpty) {
        ptr.asTypedList(bytes.length).setAll(0, bytes);
      }
      return body(ptr, bytes.length);
    } finally {
      freeInput(ptr, bytes.length);
    }
  }

  String callPtySpawn(String cwd, int cols, int rows) {
    final ptyBindings = pty!;
    return _withNativeBytes(
      utf8.encode(cwd),
      (ptr, len) => _consume(
        ptyBindings.spawn(ptr, len, cols.clamp(20, 1000), rows.clamp(5, 400)),
      ),
    );
  }

  String callPtyRead(int id) => _consume(pty!.read(id));

  void callPtyWrite(int id, List<int> bytes) {
    final ptyBindings = pty!;
    _withNativeBytes(bytes, (ptr, len) {
      _consume(ptyBindings.write(id, ptr, len));
    });
  }

  void callPtyResize(int id, int cols, int rows) {
    _consume(pty!.resize(id, cols.clamp(20, 1000), rows.clamp(5, 400)));
  }

  void callPtyClose(int id) {
    _consume(pty!.close(id));
  }

  String? callPtyForegroundProcess(int id) {
    final fn = pty?.foregroundProcess;
    if (fn == null) return null;
    return _consume(fn(id));
  }

  String _consume(_BridgeBuf buf) {
    try {
      if (buf.ptr == nullptr || buf.len == 0) {
        if (buf.isErr) throw const BridgeException('empty bridge error');
        return '';
      }
      final bytes = buf.ptr.asTypedList(buf.len);
      final text = utf8.decode(bytes);
      if (buf.isErr) {
        throw BridgeException(text);
      }
      return text;
    } finally {
      freeBuf(buf);
    }
  }

  String callZero(_ZeroArgDart fn) => _consume(fn());

  String callOne(_OneArgDart fn, String input) {
    return _withNativeBytes(
      utf8.encode(input),
      (ptr, len) => _consume(fn(ptr, len)),
    );
  }

  String callTwo(_TwoArgDart fn, String a, String b) {
    return _withNativeBytes(
      utf8.encode(a),
      (aPtr, aLen) => _withNativeBytes(
        utf8.encode(b),
        (bPtr, bLen) => _consume(fn(aPtr, aLen, bPtr, bLen)),
      ),
    );
  }
}
