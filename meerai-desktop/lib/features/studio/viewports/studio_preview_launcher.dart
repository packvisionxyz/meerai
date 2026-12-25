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
