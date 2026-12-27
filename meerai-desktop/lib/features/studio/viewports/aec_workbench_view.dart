import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import 'domain_inspect_workbench_view.dart';

class AecWorkbenchView extends StatelessWidget {
  const AecWorkbenchView({
    super.key,
    required this.client,
    required this.projectId,
    required this.assets,
    required this.title,
    this.initialRelPath,
  });

  final StudioApiClient? client;
  final String projectId;
  final List<StudioAssetInfo> assets;
  final String title;
  final String? initialRelPath;

  static const _aecKinds = {
    'ifc_model',
    'cad_drawing',
    'geo_json',
    'calc_sheet',
    'bim_schedule',
  };

  @override
  Widget build(BuildContext context) {
    return DomainInspectWorkbenchView(
      client: client,
      projectId: projectId,
      assets: assets,
      title: title,
      inspectEndpoint: 'aec/inspect',
      assetKinds: _aecKinds,
      initialRelPath: initialRelPath,
      disclaimer:
          'Preliminary draft — licensed architect or Professional Engineer (PE) review required before construction.',
    );
  }
}
