export const DOC_LANGUAGES = ['en', 'fr', 'ar'] as const;
export type DocLanguage = (typeof DOC_LANGUAGES)[number];

export const directionOf = (language: DocLanguage): 'ltr' | 'rtl' =>
  language === 'ar' ? 'rtl' : 'ltr';

/** The address of a page in one language. English has no prefix. */
export function localPath(language: DocLanguage, path: string): string {
  return language === 'en' ? path : `/${language}${path}`;
}
