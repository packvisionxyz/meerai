import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:math';

const String remoteApiTokenSlot = 'remote_api_token';

typedef SecretProcessRunner = Future<ProcessResult> Function(
  String executable,
  List<String> arguments,
);
typedef SecretProcessStarter = Future<Process> Function(
  String executable,
  List<String> arguments,
);
typedef SecretValidator = String? Function(String raw);

bool _isTruthyEnv(String? value) {
  if (value == null) return false;
  final normalized = value.trim().toLowerCase();
  return normalized == '1' || normalized == 'true' || normalized == 'yes';
}

bool isKeychainDisabledByEnv({Map<String, String>? environment}) {
  final env = environment ?? Platform.environment;
  return _isTruthyEnv(env['FLUTTER_TEST']) ||
      _isTruthyEnv(env['MEERAI_DISABLE_KEYCHAIN']);
}

class SecretStoreStatus {
  const SecretStoreStatus({
    required this.keychainAvailable,
    required this.configured,
    this.usingInMemoryFallback = false,
  });

  final bool keychainAvailable;
  final bool configured;
  final bool usingInMemoryFallback;
}

abstract class OperatorSecretStore {
  Future<SecretStoreStatus> status();
  Future<String?> readSecret();
  Future<String> generateAndStore();
  Future<void> storeSecret(String secret);
  Future<void> clearSecret();
}

String generateHighEntropySecret({Random? random}) {
  final rng = random ?? Random.secure();
  final bytes = List<int>.generate(24, (_) => rng.nextInt(256));
  return base64Url.encode(bytes).replaceAll('=', '');
}

String? validateOperatorSecret(String raw) {
  if (raw.length < 8) {
    return 'Password must be at least 8 characters.';
  }
  if (raw.trim().isEmpty) {
    return 'Password must not be whitespace only.';
  }
  for (final code in raw.codeUnits) {
    if (code < 0x20 || code == 0x7F) {
      return 'Password must not contain control characters.';
    }
  }
  return null;
}

class InMemorySecretStore implements OperatorSecretStore {
  InMemorySecretStore({
    this.keychainAvailable = true,
    String? initialSecret,
    this.validator = validateOperatorSecret,
  }) : _secret = initialSecret;

  final bool keychainAvailable;
  final SecretValidator validator;
  String? _secret;

  @override
  Future<SecretStoreStatus> status() async {
    return SecretStoreStatus(
      keychainAvailable: keychainAvailable,
      configured: _secret != null && _secret!.isNotEmpty,
      usingInMemoryFallback: !keychainAvailable && _secret != null,
    );
  }

  @override
  Future<String?> readSecret() async => _secret;

  @override
  Future<String> generateAndStore() async {
    final secret = generateHighEntropySecret();
    await storeSecret(secret);
    return secret;
  }

  @override
  Future<void> storeSecret(String secret) async {
    final validationError = validator(secret);
    if (validationError != null) {
      throw FormatException(validationError);
    }
    _secret = secret;
  }

  @override
  Future<void> clearSecret() async {
    _secret = null;
  }
}

OperatorSecretStore createDefaultOperatorSecretStore({
  required Future<String?> Function() resolveBinary,
  String? slot,
  Map<String, String>? environment,
}) {
  if (isKeychainDisabledByEnv(environment: environment)) {
    return InMemorySecretStore(keychainAvailable: false);
  }
  return CliKeychainSecretStore(
    resolveBinary: resolveBinary,
    slot: slot,
    environment: environment,
  );
}

class CliKeychainSecretStore implements OperatorSecretStore {
  CliKeychainSecretStore({
    required this.resolveBinary,
    this.slot,
    this.validator = validateOperatorSecret,
    this.timeout = const Duration(seconds: 5),
    this.runProcess,
    this.startProcess,
    this.environment,
  });

  final Future<String?> Function() resolveBinary;
  final String? slot;
  final SecretValidator validator;
  final Duration timeout;
  final SecretProcessRunner? runProcess;
  final SecretProcessStarter? startProcess;
  final Map<String, String>? environment;

  String? _memoryFallbackSecret;
  bool _usingInMemoryFallback = false;
  String? _lastPersistWarning;

  bool get usingInMemoryFallback => _usingInMemoryFallback;
  String? get lastPersistWarning => _lastPersistWarning;

  bool get _disabled => isKeychainDisabledByEnv(environment: environment);

  List<String> _slotArgs() {
    final value = slot?.trim();
    if (value == null || value.isEmpty) return const [];
    return ['--slot', value];
  }

  Future<ProcessResult> _run(String bin, List<String> args) {
    final runner = runProcess ?? Process.run;
    return runner(bin, args).timeout(timeout);
  }

  Future<Process> _start(String bin, List<String> args) {
    final starter = startProcess ?? Process.start;
    return starter(bin, args).timeout(timeout);
  }

  @override
  Future<SecretStoreStatus> status() async {
    if (_disabled) {
      return SecretStoreStatus(
        keychainAvailable: false,
        configured: _memoryFallbackSecret != null,
        usingInMemoryFallback: _usingInMemoryFallback,
      );
    }
    final bin = await resolveBinary();
    if (bin == null) {
      return SecretStoreStatus(
        keychainAvailable: false,
        configured: _memoryFallbackSecret != null,
        usingInMemoryFallback: _usingInMemoryFallback,
      );
    }
    try {
      final result = await _run(bin, [
        'daemon',
        'secret',
        'status',
        '--json',
        ..._slotArgs(),
      ]);
      if (result.exitCode != 0) {
        return SecretStoreStatus(
          keychainAvailable: false,
          configured: _memoryFallbackSecret != null,
          usingInMemoryFallback: _usingInMemoryFallback,
        );
      }
      final parsed = jsonDecode(result.stdout.toString());
      if (parsed is Map<String, dynamic>) {
        final available = parsed['keychainAvailable'] == true;
        final configured =
            (parsed['configured'] == true) || _memoryFallbackSecret != null;
        return SecretStoreStatus(
          keychainAvailable: available,
          configured: configured,
          usingInMemoryFallback: _usingInMemoryFallback,
        );
      }
    } catch (_) {}
    return SecretStoreStatus(
      keychainAvailable: false,
      configured: _memoryFallbackSecret != null,
      usingInMemoryFallback: _usingInMemoryFallback,
    );
  }

  @override
  Future<String?> readSecret() async {
    if (!_disabled) {
      final bin = await resolveBinary();
      if (bin != null) {
        try {
          final result = await _run(bin, [
            'daemon',
            'secret',
            'get',
            ..._slotArgs(),
          ]);
          if (result.exitCode == 0) {
            final value = result.stdout.toString().replaceAll(
              RegExp(r'[\r\n]+$'),
              '',
            );
            if (value.isNotEmpty) return value;
          }
        } catch (_) {}
      }
    }
    return _memoryFallbackSecret;
  }

  @override
  Future<String> generateAndStore() async {
    final secret = generateHighEntropySecret();
    await storeSecret(secret);
    return secret;
  }

  @override
  Future<void> storeSecret(String secret) async {
    final validationError = validator(secret);
    if (validationError != null) {
      throw FormatException(validationError);
    }
    if (!_disabled) {
      final bin = await resolveBinary();
      if (bin != null) {
        Process? process;
        try {
          process = await _start(bin, [
            'daemon',
            'secret',
            'set',
            '--stdin',
            ..._slotArgs(),
          ]);
          process.stdin.writeln(secret);
          await process.stdin.close().timeout(timeout);
          final exitCode = await process.exitCode.timeout(timeout);
          if (exitCode == 0) {
            _memoryFallbackSecret = null;
            _usingInMemoryFallback = false;
            _lastPersistWarning = null;
            return;
          }
        } catch (_) {
          process?.kill();
        }
      }
    }
    _memoryFallbackSecret = secret;
    _usingInMemoryFallback = true;
    _lastPersistWarning = _disabled
        ? 'OS keychain disabled; secret stored in memory only for this session.'
        : 'OS keychain unavailable; secret stored in memory only for this session.';
  }

  @override
  Future<void> clearSecret() async {
    _memoryFallbackSecret = null;
    _usingInMemoryFallback = false;
    _lastPersistWarning = null;
    if (_disabled) return;
    final bin = await resolveBinary();
    if (bin == null) return;
    try {
      await _run(bin, ['daemon', 'secret', 'clear', ..._slotArgs()]);
    } catch (_) {}
  }
}
