export const DOC_LANGUAGES = ['en', 'fr', 'ar'] as const;
export type DocLanguage = (typeof DOC_LANGUAGES)[number];

export const directionOf = (language: DocLanguage): 'ltr' | 'rtl' =>
  language === 'ar' ? 'rtl' : 'ltr';

/** The address of a page in one language. English has no prefix. */
export function localPath(language: DocLanguage, path: string): string {
  return language === 'en' ? path : `/${language}${path}`;
}

export const LANGUAGE_NAMES: Record<DocLanguage, string> = {
  en: 'English',
  fr: 'Français',
  ar: 'العربية',
};

const languageOf = (pathname: string): DocLanguage =>
  DOC_LANGUAGES.find((language) => pathname.split('/')[1] === language) ?? 'en';

/** The same guide page in another language, or that language's home for a page only English has.
 *  Guide sections have the same ids in every language, so the hash moves with the page. */
export function pathInLanguage(pathname: string, target: DocLanguage, hash = ''): string {
  const current = languageOf(pathname);
  if (current === target) return `${pathname}${hash}`;
  const path = current === 'en' ? pathname : pathname.slice(current.length + 1);
  const isGuidePage = /^\/guide\/[^/]/.test(path);
  return localPath(target, isGuidePage ? `${path}${hash}` : '/');
}
