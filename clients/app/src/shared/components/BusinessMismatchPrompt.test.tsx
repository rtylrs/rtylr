import { act, fireEvent, render, screen } from '@testing-library/react';
import { I18nextProvider } from 'react-i18next';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  capturePinnedBusinessId,
  notifyBusinessMismatch,
  resetBusinessContextForTests,
} from '@voxire/api';
import enCommon from '../../locales/en/common.json';
import i18next from '../services/i18next';
import { BusinessMismatchPrompt } from './BusinessMismatchPrompt';

describe('BusinessMismatchPrompt', () => {
  beforeEach(() => {
    resetBusinessContextForTests();
    i18next.addResourceBundle('en', 'common', enCommon, true, true);
    void i18next.changeLanguage('en');
  });

  afterEach(() => {
    resetBusinessContextForTests();
  });

  it('stays hidden until a business mismatch occurs, then prompts reload', async () => {
    const onReload = vi.fn();
    render(
      <I18nextProvider i18n={i18next}>
        <BusinessMismatchPrompt onReload={onReload} />
      </I18nextProvider>
    );

    expect(screen.queryByRole('alertdialog')).toBeNull();

    act(() => {
      notifyBusinessMismatch({
        reason: 'server_conflict',
        expectedBusinessId: '101',
        actualBusinessId: '202',
      });
    });

    const dialog = await screen.findByRole('alertdialog');
    expect(dialog).toBeTruthy();
    const reloadButton = screen.getByRole('button', { name: /reload page/i });
    fireEvent.click(reloadButton);
    expect(onReload).toHaveBeenCalledTimes(1);
  });

  it('reloads at once when someone else is signed in, without asking them', () => {
    const tokenOf = (userId: number): string =>
      `e30.${btoa(JSON.stringify({ user_id: userId, business_id: 101 })).replace(/=+$/, '')}.sig`;
    capturePinnedBusinessId(tokenOf(1));
    const onReload = vi.fn();
    render(
      <I18nextProvider i18n={i18next}>
        <BusinessMismatchPrompt onReload={onReload} />
      </I18nextProvider>
    );

    document.cookie = `token=${tokenOf(2)}; path=/`;
    window.dispatchEvent(new Event('focus'));

    expect(onReload).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole('alertdialog')).toBeNull();
    document.cookie = 'token=; Max-Age=0; path=/';
  });
});
