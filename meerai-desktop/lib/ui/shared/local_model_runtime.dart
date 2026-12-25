import 'dart:io';

import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../widgets/confirm_dialog.dart';

String formatCacheSourceLabel(String? source) {
  return switch (source) {
    'override' => 'override',
    'request_override' => 'custom',
    'config_override' => 'settings',
    'llama_cache' => 'LLAMA_CACHE',
    'hf_hub_cache' => 'HF_HUB_CACHE',
    'hf_home' => 'HF_HOME',
    _ => 'default',
  };
}

Future<void> openLocalDirectory(String dirPath) async {
  final dir = Directory(dirPath);
  if (!await dir.exists()) {
    throw FileSystemException('Directory does not exist', dirPath);
  }
  if (Platform.isMacOS) {
    await Process.run('open', [dirPath]);
  } else if (Platform.isWindows) {
    await Process.run('explorer', [dirPath]);
  } else {
    await Process.run('xdg-open', [dirPath]);
  }
}

Future<LlamaCacheCleanupResult?> confirmAndCleanLlamaCache(
  BuildContext context, {
  required Future<LlamaCacheCleanupResult> Function() cleanCache,
  String title = 'Clean llama.cpp cache?',
  String message =
      'Remove cached llama.cpp files and downloads from the configured cache directory.',
}) async {
  final confirmed = await showConfirmDialog(
    context,
    title: title,
    message: message,
    confirmLabel: 'Clean Cache',
    destructive: true,
  );
  if (!confirmed) return null;
  return cleanCache();
}
