/// <reference types="vite/types/importMeta.d.ts" />
import type { GuideLoader, GuideModuleText } from './types';

const FALLBACK_LANGUAGE = 'en';

type GuideFiles = Partial<Record<string, () => Promise<GuideModuleText>>>;

/** Exported for tests, which pass their own files. */
export function guideLoaderFrom(files: GuideFiles): GuideLoader {
  return async (language, module) => {
    const load =
      files[`./generated/${language}/${module}.json`] ??
      files[`./generated/${FALLBACK_LANGUAGE}/${module}.json`];
    return load ? load() : {};
  };
}

/** Falls back to English when the language has no file. Resolves {} when the module has none. */
export const loadGuideModule = guideLoaderFrom(
  import.meta.glob<GuideModuleText>('./generated/*/*.json', { import: 'default' })
);

const cache = new Map<string, Promise<GuideModuleText>>();

/** Shares one request between all markers of a module. A failed load is not kept. */
export function loadCachedGuideModule(
  load: GuideLoader,
  language: string,
  module: string
): Promise<GuideModuleText> {
  const key = `${language}/${module}`;
  const cached = cache.get(key);
  if (cached) return cached;

  const pending = load(language, module).catch((error: unknown) => {
    cache.delete(key);
    throw error;
  });
  cache.set(key, pending);
  return pending;
}

/** For tests only. */
export function resetGuideCache(): void {
  cache.clear();
}
