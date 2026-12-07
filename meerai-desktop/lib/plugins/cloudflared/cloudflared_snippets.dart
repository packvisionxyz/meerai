import '../../config/desktop_config.dart';
import '../../config/server_config.dart';

List<String> cloudflaredCompatibilityWarnings(ServerConfig config) {
  final warnings = <String>[];
  if (config.exposure != ExposureMode.localTunnel) {
    warnings.add(
      'Exposure mode is currently "${config.exposure.label}". Switch to "${ExposureMode.localTunnel.label}" in Access before starting a tunnel.',
    );
  }
  if (config.publicOrigins.isEmpty) {
    warnings.add(
      'No HTTPS public origin is configured. Add your tunnel URL (for example https://hub.example.com) in Access.',
    );
  }
  return warnings;
}

String buildCloudflaredIngressYaml(ServerConfig config) {
  final hosts = _extractHosts(config);
  final buf = StringBuffer()..writeln('ingress:');
  for (final host in hosts) {
    buf.writeln('  - hostname: $host');
    buf.writeln('    service: http://127.0.0.1:${config.port}');
  }
  buf.writeln('  - service: http_status:404');
  return buf.toString().trimRight();
}

String buildCloudflaredCliSnippet({
  required CloudflaredPluginConfig pluginConfig,
  required ServerConfig serverConfig,
}) {
  final binary = (pluginConfig.binaryPath?.trim().isNotEmpty == true)
      ? pluginConfig.binaryPath!.trim()
      : 'cloudflared';
  switch (pluginConfig.runMode) {
    case CloudflaredRunMode.managedToken:
      return 'TUNNEL_TOKEN="<your-cloudflare-tunnel-token>" $binary tunnel --no-autoupdate run';
    case CloudflaredRunMode.configFile:
      final cfgPath = (pluginConfig.configFilePath?.trim().isNotEmpty == true)
          ? pluginConfig.configFilePath!.trim()
          : '~/.cloudflared/config.yml';
      final tunnelName = (pluginConfig.tunnelName?.trim().isNotEmpty == true)
          ? pluginConfig.tunnelName!.trim()
          : '<tunnel-name>';
      return '$binary tunnel --no-autoupdate --config "$cfgPath" run "$tunnelName"';
  }
}

String buildCloudflareWebhookBypassNote(ServerConfig config) {
  final hosts = _extractHosts(config);
  final primary = hosts.first;
  return 'If Cloudflare Access protects https://$primary, add a scoped Bypass rule for https://$primary/api/hub/hooks/* so external webhook triggers keep working with per-trigger secrets.';
}

List<String> _extractHosts(ServerConfig config) {
  final hosts = <String>[];
  for (final raw in config.publicOrigins) {
    final uri = Uri.tryParse(raw);
    if (uri != null && uri.host.isNotEmpty) {
      hosts.add(uri.host);
    }
  }
  if (hosts.isEmpty) {
    hosts.add('hub.example.com');
  }
  return hosts;
}
