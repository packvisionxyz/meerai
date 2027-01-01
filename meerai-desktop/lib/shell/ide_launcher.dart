import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:path/path.dart' as p;

enum IdeKind {
  cursor,
  vscode,
  vscodeInsiders,
  antigravity,
  windsurf,
  zed,
  rustrover,
  intellij,
  webstorm,
  pycharm,
  goland,
  sublime,
  xcode,
}

class InstalledIde {
  const InstalledIde({
    required this.kind,
    required this.label,
    required this.executable,
    this.appBundlePath,
    this.supportsGotoLine = false,
  });

  final IdeKind kind;
  final String label;
  final String executable;
  final String? appBundlePath;
  final bool supportsGotoLine;
}

typedef IdeDetector = Future<List<InstalledIde>> Function();
typedef IdeProcessRunner = Future<bool> Function(
  String executable,
  List<String> args,
);

enum _IdeDetectionState { uninitialized, detectingInitial, ready, refreshing }

class IdeLauncher extends ChangeNotifier {
  IdeLauncher({
    IdeDetector? detector,
    IdeProcessRunner? runner,
    List<InstalledIde>? initialInstalled,
  }) : _detector = detector ?? _defaultDetectInstalledIdes,
       _runner = runner ?? _defaultRunProcess,
       _installed = initialInstalled == null
           ? const <InstalledIde>[]
           : List<InstalledIde>.unmodifiable(initialInstalled),
       _detectionState = initialInstalled != null
           ? _IdeDetectionState.ready
           : _IdeDetectionState.uninitialized;

  static final IdeLauncher instance = IdeLauncher();

  final IdeDetector _detector;
  final IdeProcessRunner _runner;
  List<InstalledIde> _installed;
  _IdeDetectionState _detectionState;
  Future<List<InstalledIde>>? _pending;
  IdeKind? _preferredKind;

  List<InstalledIde> get installed => _installed;
  bool get hasInstalledIde => _installed.isNotEmpty;
  bool get _hasDetected =>
      _detectionState == _IdeDetectionState.ready ||
      _detectionState == _IdeDetectionState.refreshing;
  bool get isDetecting =>
      _detectionState == _IdeDetectionState.detectingInitial ||
      _detectionState == _IdeDetectionState.refreshing;

  InstalledIde? get preferredIde {
    if (_installed.isEmpty) return null;
    if (_preferredKind != null) {
      for (final ide in _installed) {
        if (ide.kind == _preferredKind) return ide;
      }
    }
    return _installed.first;
  }

  bool _disposed = false;

  @override
  void dispose() {
    _disposed = true;
    super.dispose();
  }

  void _notify() {
    if (!_disposed) {
      notifyListeners();
    }
  }

  Future<List<InstalledIde>> ensureDetected({bool force = false}) {
    if (_hasDetected && !force) {
      return Future<List<InstalledIde>>.value(_installed);
    }
    if (_pending != null && !force) {
      return _pending!;
    }
    _detectionState = _hasDetected
        ? _IdeDetectionState.refreshing
        : _IdeDetectionState.detectingInitial;
    final future = _runDetection();
    _pending = future;
    _notify();
    return future;
  }

  Future<List<InstalledIde>> _runDetection() async {
    try {
      final found = await _detector();
      _installed = List<InstalledIde>.unmodifiable(found);
      if (_preferredKind != null &&
          !_installed.any((ide) => ide.kind == _preferredKind)) {
        _preferredKind = null;
      }
      return _installed;
    } catch (_) {
      _installed = const <InstalledIde>[];
      return _installed;
    } finally {
      _detectionState = _IdeDetectionState.ready;
      _pending = null;
      _notify();
    }
  }

  Future<bool> openPath(String path, {InstalledIde? ide, int? line}) async {
    final trimmed = path.trim();
    if (trimmed.isEmpty) return false;
    if (!_hasDetected) {
      await ensureDetected();
    }
    final target = ide ?? preferredIde;
    if (target == null) return false;
    if (_preferredKind != target.kind) {
      _preferredKind = target.kind;
      _notify();
    }

    if (line != null &&
        line > 0 &&
        target.supportsGotoLine &&
        target.executable.isNotEmpty) {
      final args = _gotoLineArgs(target.kind, trimmed, line);
      return _runner(target.executable, args);
    }
    if (Platform.isMacOS &&
        target.appBundlePath != null &&
        target.appBundlePath!.isNotEmpty) {
      return _runner('open', <String>['-a', target.appBundlePath!, trimmed]);
    }
    if (target.executable.isNotEmpty) {
      return _runner(target.executable, <String>[trimmed]);
    }
    return false;
  }

  static List<String> _gotoLineArgs(IdeKind kind, String path, int line) {
    return switch (kind) {
      IdeKind.vscode ||
      IdeKind.vscodeInsiders ||
      IdeKind.cursor ||
      IdeKind.windsurf ||
      IdeKind.antigravity => <String>['-g', '$path:$line'],
      IdeKind.zed || IdeKind.sublime => <String>['$path:$line'],
      _ => <String>[path],
    };
  }

  static Future<bool> _defaultRunProcess(
    String executable,
    List<String> args,
  ) async {
    try {
      await Process.start(executable, args, mode: ProcessStartMode.detached);
      return true;
    } catch (_) {
      return false;
    }
  }

  static const List<
    ({
      IdeKind kind,
      String label,
      List<String> macApps,
      List<String> bins,
      bool gotoLine,
    })
  >
  _specs = [
    (
      kind: IdeKind.cursor,
      label: 'Cursor',
      macApps: <String>['Cursor.app'],
      bins: <String>['cursor'],
      gotoLine: true,
    ),
    (
      kind: IdeKind.vscode,
      label: 'VS Code',
      macApps: <String>['Visual Studio Code.app'],
      bins: <String>['code'],
      gotoLine: true,
    ),
    (
      kind: IdeKind.vscodeInsiders,
      label: 'VS Code Insiders',
      macApps: <String>['Visual Studio Code - Insiders.app'],
      bins: <String>['code-insiders'],
      gotoLine: true,
    ),
    (
      kind: IdeKind.antigravity,
      label: 'Antigravity',
      macApps: <String>['Antigravity.app'],
      bins: <String>['agy', 'antigravity'],
      gotoLine: true,
    ),
    (
      kind: IdeKind.windsurf,
      label: 'Windsurf',
      macApps: <String>['Windsurf.app'],
      bins: <String>['windsurf'],
      gotoLine: true,
    ),
    (
      kind: IdeKind.zed,
      label: 'Zed',
      macApps: <String>['Zed.app'],
      bins: <String>['zed'],
      gotoLine: true,
    ),
    (
      kind: IdeKind.rustrover,
      label: 'RustRover',
      macApps: <String>['RustRover.app'],
      bins: <String>['rustrover'],
      gotoLine: false,
    ),
    (
      kind: IdeKind.intellij,
      label: 'IntelliJ IDEA',
      macApps: <String>['IntelliJ IDEA.app', 'IntelliJ IDEA CE.app'],
      bins: <String>['idea'],
      gotoLine: false,
    ),
    (
      kind: IdeKind.webstorm,
      label: 'WebStorm',
      macApps: <String>['WebStorm.app'],
      bins: <String>['webstorm'],
      gotoLine: false,
    ),
    (
      kind: IdeKind.pycharm,
      label: 'PyCharm',
      macApps: <String>['PyCharm.app', 'PyCharm CE.app'],
      bins: <String>['pycharm'],
      gotoLine: false,
    ),
    (
      kind: IdeKind.goland,
      label: 'GoLand',
      macApps: <String>['GoLand.app'],
      bins: <String>['goland'],
      gotoLine: false,
    ),
    (
      kind: IdeKind.sublime,
      label: 'Sublime Text',
      macApps: <String>['Sublime Text.app'],
      bins: <String>['subl'],
      gotoLine: true,
    ),
    (
      kind: IdeKind.xcode,
      label: 'Xcode',
      macApps: <String>['Xcode.app'],
      bins: <String>[],
      gotoLine: false,
    ),
  ];

  static Future<List<InstalledIde>> _defaultDetectInstalledIdes() async {
    if (Platform.environment.containsKey('FLUTTER_TEST')) {
      return const <InstalledIde>[];
    }
    final searchDirs = _executableSearchDirs();
    final macAppDirs = _macAppSearchDirs();
    final results = <InstalledIde>[];
    final winProgramsDir = Platform.isWindows
        ? _windowsProgramDirs()
        : const <String>[];

    for (final spec in _specs) {
      String? appBundlePath;
      String executable = '';

      if (Platform.isMacOS) {
        for (final dir in macAppDirs) {
          for (final app in spec.macApps) {
            final candidate = p.join(dir, app);
            if (await Directory(candidate).exists()) {
              appBundlePath = candidate;
              break;
            }
          }
          if (appBundlePath != null) break;
        }
      }

      if (Platform.isWindows) {
        executable = await _findWindowsExecutable(
          spec.bins,
          searchDirs,
          winProgramsDir,
        );
      } else {
        executable = await _findUnixExecutable(spec.bins, searchDirs);
      }

      if (appBundlePath != null || executable.isNotEmpty) {
        results.add(
          InstalledIde(
            kind: spec.kind,
            label: spec.label,
            executable: executable,
            appBundlePath: appBundlePath,
            supportsGotoLine: spec.gotoLine,
          ),
        );
      }
    }

    return results;
  }

  static List<String> _macAppSearchDirs() {
    if (!Platform.isMacOS) return const <String>[];
    final home = Platform.environment['HOME'] ?? '';
    return <String>[
      '/Applications',
      if (home.isNotEmpty) p.join(home, 'Applications'),
    ];
  }

  static List<String> _executableSearchDirs() {
    final dirs = <String>{};
    final pathEnv = Platform.environment['PATH'] ?? '';
    final separator = Platform.isWindows ? ';' : ':';
    for (final entry in pathEnv.split(separator)) {
      final trimmed = entry.trim();
      if (trimmed.isNotEmpty) dirs.add(trimmed);
    }
    if (Platform.isMacOS) {
      dirs.add('/opt/homebrew/bin');
      dirs.add('/usr/local/bin');
    } else if (Platform.isLinux) {
      final home = Platform.environment['HOME'] ?? '';
      if (home.isNotEmpty) dirs.add(p.join(home, '.local', 'bin'));
      dirs.add('/usr/local/bin');
      dirs.add('/usr/bin');
      dirs.add('/snap/bin');
    }
    return dirs.toList(growable: false);
  }

  static List<String> _windowsProgramDirs() {
    final dirs = <String>{};
    final localAppData = Platform.environment['LOCALAPPDATA'] ?? '';
    if (localAppData.isNotEmpty) {
      final programs = p.join(localAppData, 'Programs');
      dirs.add(p.join(programs, 'Microsoft VS Code', 'bin'));
      dirs.add(p.join(programs, 'Microsoft VS Code Insiders', 'bin'));
      dirs.add(p.join(programs, 'cursor', 'resources', 'app', 'bin'));
      dirs.add(p.join(programs, 'Windsurf', 'bin'));
      dirs.add(p.join(programs, 'Antigravity', 'bin'));
      dirs.add(p.join(programs, 'Zed'));
    }
    final programFiles = Platform.environment['ProgramFiles'] ?? '';
    if (programFiles.isNotEmpty) {
      dirs.add(p.join(programFiles, 'Sublime Text'));
    }
    return dirs.toList(growable: false);
  }

  static Future<String> _findUnixExecutable(
    List<String> bins,
    List<String> dirs,
  ) async {
    for (final bin in bins) {
      for (final dir in dirs) {
        final candidate = p.join(dir, bin);
        if (await File(candidate).exists()) {
          return candidate;
        }
      }
    }
    return '';
  }

  static Future<String> _findWindowsExecutable(
    List<String> bins,
    List<String> pathDirs,
    List<String> programDirs,
  ) async {
    const exts = <String>['.cmd', '.exe', ''];
    final allDirs = <String>[...pathDirs, ...programDirs];
    for (final bin in bins) {
      for (final dir in allDirs) {
        for (final ext in exts) {
          final candidate = p.join(dir, '$bin$ext');
          if (await File(candidate).exists()) {
            return candidate;
          }
        }
      }
    }
    return '';
  }
}
