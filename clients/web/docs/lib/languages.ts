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

/** The same guide page in another language, or that language's home for a page only English has. */
export function pathInLanguage(pathname: string, target: DocLanguage): string {
  const path = pathname.replace(/^\/(fr|ar)(?=\/|$)/, '');
  const isGuidePage = /^\/guide\/[^/]/.test(path);
  return localPath(target, isGuidePage ? path : '/');
}
