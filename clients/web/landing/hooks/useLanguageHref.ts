import { createContext, useContext } from 'react';
import { useRouter } from 'next/router';

import { languageHref } from '../lib/locales';

/** The blog page being read, in the other languages that have it. */
export const PageAlternates = createContext<{ locale: string; path: string }[]>([]);

/** The link to this page in another language, by language code. */
export function useLanguageHref(): (code: string) => string {
  const { asPath } = useRouter();
  const alternates = useContext(PageAlternates);
  return (code) => languageHref(asPath, code, alternates);
}
