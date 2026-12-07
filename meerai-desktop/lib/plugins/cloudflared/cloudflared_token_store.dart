import 'dart:convert';
import 'dart:io';

import '../../daemon/secret_store.dart';

abstract class PluginSecretStore {
  Future<SecretStoreStatus> status();
  Future<String?> readSecret();
  Future<void> storeSecret(String secret);
  Future<void> clearSecret();
}

String? validateCloudflaredToken(String raw) {
  if (raw.isEmpty) {
    return 'Tunnel token must not be empty.';
  }
  if (raw.contains(RegExp(r'\s'))) {
    return 'Tunnel token must not contain whitespace.';
  }
  for (final code in raw.codeUnits) {
    if (code < 0x20 || code == 0x7F) {
      return 'Tunnel token must not contain control characters.';
    }
  }
  return null;
}

class CliSlotSecretStore implements PluginSecretStore {
  CliSlotSecretStore({
    required this.resolveBinary,
    this.slot = 'cloudflared_token',
  });

  final Future<String?> Function() resolveBinary;
  final String slot;
  String? _memoryFallbackSecret;

  @override
  Future<SecretStoreStatus> status() async {
    final bin = await resolveBinary();
    if (bin == null) {
      return SecretStoreStatus(
        keychainAvailable: false,
        configured: _memoryFallbackSecret != null,
      );
    }
    try {
      final result = await Process.run(
        bin,
        ['daemon', 'secret', 'status', '--json', '--slot', slot],
      );
      if (result.exitCode != 0) {
        return SecretStoreStatus(
          keychainAvailable: false,
          configured: _memoryFallbackSecret != null,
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
        );
      }
    } catch (_) {}
    return SecretStoreStatus(
      keychainAvailable: false,
      configured: _memoryFallbackSecret != null,
    );
  }

  @override
  Future<String?> readSecret() async {
    final bin = await resolveBinary();
    if (bin != null) {
      try {
        final result = await Process.run(
          bin,
          ['daemon', 'secret', 'get', '--slot', slot],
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
  Future<void> storeSecret(String secret) async {
    final validationError = validateCloudflaredToken(secret);
    if (validationError != null) {
      throw FormatException(validationError);
    }
    final bin = await resolveBinary();
    if (bin != null) {
      try {
        final process = await Process.start(
          bin,
          ['daemon', 'secret', 'set', '--stdin', '--slot', slot],
        );
        process.stdin.writeln(secret);
        await process.stdin.close();
        final exitCode = await process.exitCode;
        if (exitCode == 0) {
          _memoryFallbackSecret = secret;
          return;
        }
      } catch (_) {}
    }
    _memoryFallbackSecret = secret;
  }

  @override
  Future<void> clearSecret() async {
    _memoryFallbackSecret = null;
    final bin = await resolveBinary();
    if (bin == null) return;
    try {
      await Process.run(bin, ['daemon', 'secret', 'clear', '--slot', slot]);
    } catch (_) {}
  }
}
