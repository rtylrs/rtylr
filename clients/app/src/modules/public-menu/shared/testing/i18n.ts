import path from 'node:path';

import { initTestI18nFrom } from '../../../../../test/i18nTestInstance';

/**
 * Initialise i18next from this app's real locale files, plus Rennili's, whose
 * order steps the order page shows (the Portal loads both). See the shared
 * implementation for why an identity `t` mock is not the alternative.
 */
export function initTestI18n(lang: string = 'en'): Promise<void> {
  return initTestI18nFrom(path.resolve(__dirname, '../../locales'), lang, [
    path.resolve(__dirname, '../../../pager/locales'),
  ]);
}
