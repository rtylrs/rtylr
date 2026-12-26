import { encodeListTeamResponse } from '@voxire/voxie/hub/team/members/v1/types';
import { encodeListGroupsResponse } from '@voxire/voxie/hub/team/groups/v1/types';
import { encodeListAccessRequestsResponse } from '@voxire/voxie/hub/team/access/v1/types';
import { encodeGetMySubscriptionResponse } from '@voxire/voxie/hub/subscription/v1/types';
import { expect, test } from '../fixtures';
import { expectNoHorizontalOverflow } from './support/checks';
import { stubRead } from './support/reads';
import { MOBILE_LANGUAGES, PORTAL_URL, stubMobileSession } from './support/session';

for (const language of MOBILE_LANGUAGES) {
  test(`member actions are reachable without scrolling sideways (${language})`, async ({
    page,
    context,
  }) => {
    await stubMobileSession(page, context, { language });
    const fullName = 'Alexandra Papadopoulos Montgomery';
    await stubRead(page, '/hub/team/members/v1/members', () =>
      encodeListTeamResponse({
        total: 1,
        users: [
          {
            id: '42',
            fullName,
            email: 'alexandra.montgomery@example.test',
            memberType: 'admin',
            isActive: true,
            licensedAppIds: ['crm', 'hr', 'flow'],
          },
        ],
      })
    );
    await stubRead(page, '/hub/team/groups/v1/groups', () => encodeListGroupsResponse({ groups: [] }));
    await stubRead(page, '/hub/team/access/v1/requests', () =>
      encodeListAccessRequestsResponse({ requests: [] })
    );
    await stubRead(page, '/hub/subscription/v1/my', () =>
      encodeGetMySubscriptionResponse({ subscription: { id: '1', seatCount: 5, status: 'active' } })
    );
    await page.goto(`${PORTAL_URL}/team`);
    await expect(page.getByRole('button', { name: fullName })).toBeInViewport();
    const actions = page.getByRole('button', {
      name: language === 'ar' ? 'إجراءات العضو' : 'Member actions',
    });
    await expect(actions).toBeInViewport({ ratio: 1 });
    await expectNoHorizontalOverflow(page);
    await actions.click();
    await expect(page.getByRole('menu')).toBeVisible();
  });
}
