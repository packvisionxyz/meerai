import 'agent_api_client.dart';
import 'hub_api_client.dart';
import 'server_target.dart';
import 'studio_api_client.dart';

typedef AgentClientFactory = AgentApiClient Function(ServerTarget target);
typedef HubClientFactory = HubApiClient Function(ServerTarget target);
typedef StudioClientFactory = StudioApiClient Function(ServerTarget target);
