import type { BrowserContext, Page } from '../../fixtures';
import { PORTAL_URL, stubPortalSession } from '../../portal-session';
import { GRANTABLE_APPS } from '../../../src/shared/config/appNames';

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
  await context.addCookies([{ name: 'language', value: language, url: PORTAL_URL }]);
}
