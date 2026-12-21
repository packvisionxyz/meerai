import 'dart:convert';
import 'dart:io';
import 'dart:math';

const String remoteApiTokenSlot = 'remote_api_token';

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

class CliKeychainSecretStore implements OperatorSecretStore {
  CliKeychainSecretStore({
    required this.resolveBinary,
    this.slot,
  });

  final Future<String?> Function() resolveBinary;
  final String? slot;
  String? _memoryFallbackSecret;
  bool _usingInMemoryFallback = false;
  String? _lastPersistWarning;

  bool get usingInMemoryFallback => _usingInMemoryFallback;
  String? get lastPersistWarning => _lastPersistWarning;

  List<String> _slotArgs() {
    final value = slot?.trim();
    if (value == null || value.isEmpty) return const [];
    return ['--slot', value];
  }

  @override
  Future<SecretStoreStatus> status() async {
    final bin = await resolveBinary();
    if (bin == null) {
      return SecretStoreStatus(
        keychainAvailable: false,
        configured: _memoryFallbackSecret != null,
        usingInMemoryFallback: _usingInMemoryFallback,
      );
    }
    try {
      final result = await Process.run(
        bin,
        ['daemon', 'secret', 'status', '--json', ..._slotArgs()],
      );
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
    final bin = await resolveBinary();
    if (bin != null) {
      try {
        final result = await Process.run(
          bin,
          ['daemon', 'secret', 'get', ..._slotArgs()],
        );
        if (result.exitCode == 0) {
          final value =
              result.stdout.toString().replaceAll(RegExp(r'[\r\n]+$'), '');
          if (value.isNotEmpty) return value;
        }
      } catch (_) {}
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
    final validationError = validateOperatorSecret(secret);
    if (validationError != null) {
      throw FormatException(validationError);
    }
    final bin = await resolveBinary();
    if (bin != null) {
      try {
        final process = await Process.start(
          bin,
          ['daemon', 'secret', 'set', '--stdin', ..._slotArgs()],
        );
        process.stdin.writeln(secret);
        await process.stdin.close();
        final exitCode = await process.exitCode;
        if (exitCode == 0) {
          _memoryFallbackSecret = secret;
          _usingInMemoryFallback = false;
          _lastPersistWarning = null;
          return;
        }
      } catch (_) {}
    }
    _memoryFallbackSecret = secret;
    _usingInMemoryFallback = true;
    _lastPersistWarning =
        'OS keychain unavailable; secret stored in memory only for this session.';
  }

  @override
  Future<void> clearSecret() async {
    _memoryFallbackSecret = null;
    _usingInMemoryFallback = false;
    _lastPersistWarning = null;
    final bin = await resolveBinary();
    if (bin == null) return;
    try {
      await Process.run(bin, ['daemon', 'secret', 'clear', ..._slotArgs()]);
    } catch (_) {}
  }
}
