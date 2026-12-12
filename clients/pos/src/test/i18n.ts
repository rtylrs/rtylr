import { initI18n } from "@voxire/i18n";
import { setI18n } from "react-i18next";
import ar from "../locales/ar/translation.json";
import en from "../locales/en/translation.json";
import fr from "../locales/fr/translation.json";

/**
 * The real POS locale files, loaded the way the app loads them.
 *
 * Tests read the real English rather than mocking `useTranslation` with an
 * identity `t`. With an identity mock the assertion and the component agree on
 * a key that may never resolve, so a screen of dotted paths passes. Here an
 * assertion written in English also proves the lookup.
 *
 * `@voxire/i18n` and the POS components resolve different copies of
 * `react-i18next`. The app bridges them with `I18nextProvider` in `main.tsx`;
 * tests render components on their own, so `setI18n` registers the instance
 * with the copy the components use.
 */
const trees: Record<string, Record<string, unknown>> = { en, fr, ar };

const i18n = initI18n({
  loadResource: (lang) => Promise.resolve(trees[lang] ?? {}),
});
setI18n(i18n);

/** Resolves once every language is loaded, so a test can switch at once. */
export async function initTestI18n(): Promise<void> {
  await i18n.loadLanguages(Object.keys(trees));
  if (!i18n.hasLoadedNamespace("translation")) {
    await new Promise<void>((resolve) =>
      i18n.on("initialized", () => resolve()),
    );
  }
}

/** Switches the language for one test; the setup file resets it to English. */
export async function switchLanguage(lang: "en" | "fr" | "ar"): Promise<void> {
  await i18n.changeLanguage(lang);
}

export default i18n;
