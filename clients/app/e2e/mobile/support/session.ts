import type { BrowserContext, Page } from '../../fixtures';
import { PORTAL_URL, stubPortalSession } from '../../portal-session';

export { PORTAL_URL };

export type MobileLanguage = 'en' | 'ar';
export const MOBILE_LANGUAGES: MobileLanguage[] = ['en', 'ar'];

/** Every app the phone app bar can show an owner. */
export const ALL_APP_IDS = ['insights', 'flow', 'crm', 'erp', 'finance', 'hr', 'menu', 'pos'];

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
