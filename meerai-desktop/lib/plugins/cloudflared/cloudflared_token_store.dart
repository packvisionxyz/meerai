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
    required Future<String?> Function() resolveBinary,
    this.slot = 'cloudflared_token',
    Duration timeout = const Duration(seconds: 5),
    SecretProcessRunner? runProcess,
    SecretProcessStarter? startProcess,
    Map<String, String>? environment,
  }) : _delegate = CliKeychainSecretStore(
         resolveBinary: resolveBinary,
         slot: slot,
         validator: validateCloudflaredToken,
         timeout: timeout,
         runProcess: runProcess,
         startProcess: startProcess,
         environment: environment,
       );

  final String slot;
  final CliKeychainSecretStore _delegate;

  @override
  Future<SecretStoreStatus> status() => _delegate.status();

  @override
  Future<String?> readSecret() => _delegate.readSecret();

  @override
  Future<void> storeSecret(String secret) => _delegate.storeSecret(secret);

  @override
  Future<void> clearSecret() => _delegate.clearSecret();
}
