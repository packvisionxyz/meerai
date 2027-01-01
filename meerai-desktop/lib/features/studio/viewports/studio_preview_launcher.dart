import 'package:url_launcher/url_launcher.dart';

import '../../../api/studio_api_client.dart';

Future<void> launchStudioPreview(
  StudioApiClient client,
  String projectId, {
  String? assetId,
  String? kind,
  String? sceneUrl,
}) async {
  final uri = await client.buildPreviewLaunchUri(
    projectId,
    assetId: assetId,
    kind: kind,
    sceneUrl: sceneUrl,
  );
  await launchUrl(uri, mode: LaunchMode.externalApplication);
}

Future<StudioLivePreviewStatus> launchStudioLivePreview(
  StudioApiClient client,
  String projectId, {
  String? dir,
  bool build = false,
  bool operatorConfirmed = false,
}) async {
  final status = await client.startLivePreview(
    projectId,
    dir: dir,
    build: build,
    operatorConfirmed: operatorConfirmed,
  );
  final rawUrl = status.url;
  if (rawUrl != null && rawUrl.isNotEmpty) {
    final uri = Uri.tryParse(rawUrl);
    if (uri != null) {
      await launchUrl(uri, mode: LaunchMode.externalApplication);
    }
  }
  return status;
}
