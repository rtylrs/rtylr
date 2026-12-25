import {
  encodeResolveFeaturesResponse,
  encodeResolveMyFeaturesResponse,
} from '@voxire/voxie/hub/feature/v1/types';
import {
  encodeGetNotificationProfileResponse,
  encodeGetPreferencesResponse,
  encodeUpdateNotificationProfileResponse,
} from '@voxire/voxie/hub/notification/v1/types';
import {
  encodeGetGuidePreferencesResponse,
  encodeGetPortalLayoutResponse,
} from '@voxire/voxie/hub/portal/v1/types';
import { encodeListBusinessAvatarsResponse } from '@voxire/voxie/hub/user/v1/types';
import type { BrowserContext, Page, Route } from '../../fixtures';
import { PORTAL_URL, stubPortalSession } from '../../portal-session';
import { GRANTABLE_APPS } from '../../../src/shared/config/appNames';
import { failAsLeak } from './unstubbed';

export { PORTAL_URL };

export type MobileLanguage = 'en' | 'ar';
export const MOBILE_LANGUAGES: MobileLanguage[] = ['en', 'ar'];

/** Every app a business can hold, from the list the Portal itself grants from. */
export const ALL_APP_IDS: string[] = [...GRANTABLE_APPS];

interface MobileSessionOptions {
  language?: MobileLanguage;
  isOwner?: boolean;
  appIds?: string[];
  permissions?: string[];
}

/** Answers reads only, so a write nobody stubbed still fails as a TEST_LEAK. */
const onRead = (json: unknown) => (route: Route) =>
  route.request().method() === 'GET' ? route.fulfill({ json }) : route.fallback();

/**
 * `stubPortalSession` answers any method on the notification routes with 200.
 * This refuses the writes, so marking a notification read fails until a spec
 * stubs it.
 */
const refuseWrite = (route: Route): Promise<void> =>
  ['GET', 'OPTIONS'].includes(route.request().method()) ? route.fallback() : failAsLeak(route);

/**
 * What the shell asks for on every screen, answered empty: no feature flags,
 * no saved layout, no avatars, default notification choices, no live channel.
 * The guide is on, with its one-time note already answered.
 * A later `page.route` for the same URL wins over these.
 */
async function stubShellDefaults(page: Page, language: MobileLanguage): Promise<void> {
  await page.route('**/hub/feature/v1/features', (route) =>
    route.fulfill({ json: encodeResolveFeaturesResponse({ features: {} }) })
  );
  await page.route('**/hub/feature/v1/features/me', (route) =>
    route.fulfill({ json: encodeResolveMyFeaturesResponse({ features: {} }) })
  );
  await page.route('**/portal/layout', onRead(encodeGetPortalLayoutResponse({})));
  await page.route(
    '**/portal/guide',
    onRead(encodeGetGuidePreferencesResponse({ guide: { enabled: true, introSeen: true } }))
  );
  await page.route(
    '**/hub/user/v1/users/avatars',
    onRead(encodeListBusinessAvatarsResponse({ avatars: [] }))
  );
  await page.route(
    '**/hub/notification/v1/preferences',
    onRead(encodeGetPreferencesResponse({ preferences: [], workspace: [] }))
  );
  // The shell saves the reading language here on its own, so that write is answered too.
  await page.route('**/hub/notification/v1/profile', (route) =>
    route.fulfill({
      json:
        route.request().method() === 'GET'
          ? encodeGetNotificationProfileResponse({ language })
          : encodeUpdateNotificationProfileResponse({ message: 'saved' }),
    })
  );
  // No ticket means the shell does not open its live channel.
  await page.route('**/dash/ws-ticket', (route) => route.fulfill({ json: {} }));
}

/**
 * Signs in as an owner with every app and picks the language the way the
 * Portal does: the `language` cookie, which `initI18n` reads at startup to set
 * `lang` and `dir` on the document. Call before `page.goto`.
 */
export async function stubMobileSession(
  page: Page,
  context: BrowserContext,
  { language = 'en', isOwner = true, appIds = ALL_APP_IDS, permissions }: MobileSessionOptions = {}
): Promise<void> {
  await stubPortalSession(page, context, { isOwner, appIds, permissions });
  await page.route('**/hub/notification/v1/notifications**', refuseWrite);
  await page.route('**/hub/notification/v1/notifications/**', refuseWrite);
  await stubShellDefaults(page, language);
  await context.addCookies([{ name: 'language', value: language, url: PORTAL_URL }]);
}
