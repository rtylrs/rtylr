import { createOneKitClient, createRestRouteClient } from '@voxire/api';
import { AiServiceClient } from '@voxire/voxie/hub/ai/v1/client';
import { BusinessServiceClient } from '@voxire/voxie/hub/business/v1/client';
import { ConfigServiceClient } from '@voxire/voxie/hub/config/v1/client';
import { CurrencyServiceClient } from '@voxire/voxie/hub/currency/v1/client';
import { DeveloperServiceClient } from '@voxire/voxie/hub/developer/v1/client';
import { GitHubServiceClient } from '@voxire/voxie/flow/github/v2/client';
import { StaffServiceClient } from '@voxire/voxie/hr/staff/v1/client';
import { IntegrationServiceClient } from '@voxire/voxie/hub/integration/v1/client';
import { MenuServiceClient } from '@voxire/voxie/hub/menu/v1/client';
import { NotificationServiceClient } from '@voxire/voxie/hub/notification/v1/client';
import { PermissionServiceClient } from '@voxire/voxie/hub/permission/v1/client';
import { SecurityServiceClient } from '@voxire/voxie/hub/security/v1/client';
import { SubscriptionServiceClient } from '@voxire/voxie/hub/subscription/v1/client';
import { AccessServiceClient } from '@voxire/voxie/hub/team/access/v1/client';
import { GroupsServiceClient } from '@voxire/voxie/hub/team/groups/v1/client';
import { OnboardingServiceClient } from '@voxire/voxie/hub/team/onboarding/v1/client';
import { UserServiceClient } from '@voxire/voxie/hub/user/v1/client';
import { LocationServiceClient } from '@voxire/voxie/pos/location/v1/client';
import { OrderServiceClient } from '@voxire/voxie/pos/orders/v1/client';
import { ReasonServiceClient } from '@voxire/voxie/pos/reason/v1/client';
import { TableServiceClient } from '@voxire/voxie/pos/table/v1/client';

export const aiClient = createOneKitClient(AiServiceClient, 'dash');
export const businessClient = createOneKitClient(BusinessServiceClient, 'dash');
export const configClient = createOneKitClient(ConfigServiceClient, 'dash');
export const currencyClient = createOneKitClient(CurrencyServiceClient, 'dash');
export const developerClient = createOneKitClient(DeveloperServiceClient, 'dash');
export const integrationClient = createOneKitClient(IntegrationServiceClient, 'dash');
export const githubClient = createOneKitClient(GitHubServiceClient, 'dash');
export const hrStaffClient = createOneKitClient(StaffServiceClient, 'dash');
export const menuClient = createOneKitClient(MenuServiceClient, 'dash');
export const notificationClient = createOneKitClient(NotificationServiceClient, 'dash');
export const permissionClient = createOneKitClient(PermissionServiceClient, 'dash');
export const securityClient = createOneKitClient(SecurityServiceClient, 'dash');
export const subscriptionClient = createOneKitClient(SubscriptionServiceClient, 'dash');
export const accessClient = createOneKitClient(AccessServiceClient, 'dash');
export const groupsClient = createOneKitClient(GroupsServiceClient, 'dash');
export const onboardingClient = createOneKitClient(OnboardingServiceClient, 'dash');
export const userClient = createOneKitClient(UserServiceClient, 'dash');
export const posLocationClient = createOneKitClient(LocationServiceClient, 'dash');
export const orderClient = createOneKitClient(OrderServiceClient, 'dash');
export const reasonClient = createOneKitClient(ReasonServiceClient, 'dash');
export const tableClient = createOneKitClient(TableServiceClient, 'dash');
export const rest = createRestRouteClient('dash');

// pos/orders/compat/v1 and hub/settings/compat/v1 have no contract in voxie
// (#894). useOrders and the SMTP test use the REST transport in ./api, which is
// what they used before the oneKit migration.
