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

  bool get isPtySupported => _native?.ptySpawn != null;

  String? get loadError => _loadError;

  PtySpawnResult? ptySpawn({
    required String cwd,
    int cols = 80,
    int rows = 24,
  }) {
    final native = _native;
    if (native == null || native.ptySpawn == null) return null;
    final raw = native.callPtySpawn(cwd, cols, rows);
    final decoded = jsonDecode(raw) as Map<String, dynamic>;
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
    final fn = native?.ptyRead;
    if (native == null || fn == null) {
      return const PtyReadResult(exited: true);
    }
    final raw = native._consume(fn(id));
    final decoded = jsonDecode(raw) as Map<String, dynamic>;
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
    if (native == null || native.ptyWrite == null) return;
    native.callPtyWrite(id, bytes);
  }

  void ptyResize(int id, {required int cols, required int rows}) {
    final native = _native;
    final fn = native?.ptyResize;
    if (native == null || fn == null) return;
    native._consume(fn(id, cols, rows));
  }

  void ptyClose(int id) {
    final native = _native;
    final fn = native?.ptyClose;
    if (native == null || fn == null) return;
    try {
      native._consume(fn(id));
    } catch (_) {}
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

  List<Map<String, dynamic>> listCommands() {
    final native = _native;
    if (native == null) {
      return const [];
    }
    final raw = native.callZero(native.listCommands);
    final decoded = jsonDecode(raw);
    if (decoded is! List) return const [];
    return decoded
        .whereType<Map>()
        .map((e) => Map<String, dynamic>.from(e))
        .toList(growable: false);
  }

  Map<String, dynamic>? parseSlashCommand(String input) {
    final native = _native;
    if (native == null) {
      return null;
    }
    final raw = native.callOne(native.parseSlashCommand, input);
    final decoded = jsonDecode(raw);
    if (decoded is Map) return Map<String, dynamic>.from(decoded);
    return null;
  }

  List<Map<String, dynamic>> completeCommand(String prefix) {
    final native = _native;
    if (native == null) {
      return const [];
    }
    final raw = native.callOne(native.completeCommand, prefix);
    final decoded = jsonDecode(raw);
    if (decoded is! List) return const [];
    return decoded
        .whereType<Map>()
        .map((e) => Map<String, dynamic>.from(e))
        .toList(growable: false);
  }

  Map<String, dynamic> validateProtocolJson(String kind, String rawJson) {
    final native = _native;
    if (native == null) {
      return jsonDecode(rawJson) as Map<String, dynamic>;
    }
    final canonical = native.callTwo(
      native.validateProtocolJson,
      kind,
      rawJson,
    );
    return jsonDecode(canonical) as Map<String, dynamic>;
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
    this.ptySpawn,
    this.ptyRead,
    this.ptyWrite,
    this.ptyResize,
    this.ptyClose,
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
      ptySpawn: lib.providesSymbol('meerai_pty_spawn')
          ? lib.lookupFunction<_PtySpawnNative, _PtySpawnDart>(
              'meerai_pty_spawn',
            )
          : null,
      ptyRead: lib.providesSymbol('meerai_pty_read')
          ? lib.lookupFunction<_PtyIdNative, _PtyIdDart>('meerai_pty_read')
          : null,
      ptyWrite: lib.providesSymbol('meerai_pty_write')
          ? lib.lookupFunction<_PtyWriteNative, _PtyWriteDart>(
              'meerai_pty_write',
            )
          : null,
      ptyResize: lib.providesSymbol('meerai_pty_resize')
          ? lib.lookupFunction<_PtyResizeNative, _PtyResizeDart>(
              'meerai_pty_resize',
            )
          : null,
      ptyClose: lib.providesSymbol('meerai_pty_close')
          ? lib.lookupFunction<_PtyIdNative, _PtyIdDart>('meerai_pty_close')
          : null,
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
  final _PtySpawnDart? ptySpawn;
  final _PtyIdDart? ptyRead;
  final _PtyWriteDart? ptyWrite;
  final _PtyResizeDart? ptyResize;
  final _PtyIdDart? ptyClose;

  String callPtySpawn(String cwd, int cols, int rows) {
    final fn = ptySpawn!;
    final bytes = utf8.encode(cwd);
    final ptr = alloc(bytes.length);
    if (ptr == nullptr) {
      throw const BridgeException('native allocation failed');
    }
    try {
      if (bytes.isNotEmpty) {
        ptr.asTypedList(bytes.length).setAll(0, bytes);
      }
      return _consume(fn(ptr, bytes.length, cols.clamp(20, 1000), rows.clamp(5, 400)));
    } finally {
      freeInput(ptr, bytes.length);
    }
  }

  void callPtyWrite(int id, List<int> bytes) {
    final fn = ptyWrite!;
    final ptr = alloc(bytes.length);
    if (ptr == nullptr) {
      throw const BridgeException('native allocation failed');
    }
    try {
      if (bytes.isNotEmpty) {
        ptr.asTypedList(bytes.length).setAll(0, bytes);
      }
      _consume(fn(id, ptr, bytes.length));
    } finally {
      freeInput(ptr, bytes.length);
    }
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
    final bytes = utf8.encode(input);
    final ptr = alloc(bytes.length);
    if (ptr == nullptr) {
      throw const BridgeException('native allocation failed');
    }
    try {
      if (bytes.isNotEmpty) {
        ptr.asTypedList(bytes.length).setAll(0, bytes);
      }
      return _consume(fn(ptr, bytes.length));
    } finally {
      freeInput(ptr, bytes.length);
    }
  }

  String callTwo(_TwoArgDart fn, String a, String b) {
    final aBytes = utf8.encode(a);
    final bBytes = utf8.encode(b);
    final aPtr = alloc(aBytes.length);
    if (aPtr == nullptr) {
      throw const BridgeException('native allocation failed');
    }
    final bPtr = alloc(bBytes.length);
    if (bPtr == nullptr) {
      freeInput(aPtr, aBytes.length);
      throw const BridgeException('native allocation failed');
    }
    try {
      if (aBytes.isNotEmpty) {
        aPtr.asTypedList(aBytes.length).setAll(0, aBytes);
      }
      if (bBytes.isNotEmpty) {
        bPtr.asTypedList(bBytes.length).setAll(0, bBytes);
      }
      return _consume(fn(aPtr, aBytes.length, bPtr, bBytes.length));
    } finally {
      freeInput(aPtr, aBytes.length);
      freeInput(bPtr, bBytes.length);
    }
  }
}
