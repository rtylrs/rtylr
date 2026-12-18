import { act, fireEvent, render, screen } from '@testing-library/react';
import { I18nextProvider } from 'react-i18next';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  capturePinnedBusinessId,
  hasBusinessMismatch,
  notifyBusinessMismatch,
  resetBusinessContextForTests,
} from '@voxire/api';
import enCommon from '../../locales/en/common.json';
import i18next from '../services/i18next';
import { BusinessMismatchPrompt } from './BusinessMismatchPrompt';

const tokenOf = (userId: number): string =>
  `e30.${btoa(JSON.stringify({ user_id: userId, business_id: 101 })).replace(/=+$/, '')}.sig`;

const look = (cookie: string): void => {
  document.cookie = cookie;
  act(() => {
    window.dispatchEvent(new Event('focus'));
  });
};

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

  it('leaves no filters of the previous person in their tab', () => {
    // The new tab has already stored the new person, so only this tab knows.
    localStorage.setItem('user-store', JSON.stringify({ state: { user: { id: 2 } }, version: 0 }));
    localStorage.setItem('portal-theme', 'dark');
    sessionStorage.setItem('crm-sales-lead-filters:101', '{"search":"vip"}');
    capturePinnedBusinessId(tokenOf(1));
    const keptAtReload: number[] = [];
    render(
      <I18nextProvider i18n={i18next}>
        <BusinessMismatchPrompt onReload={() => keptAtReload.push(sessionStorage.length)} />
      </I18nextProvider>
    );

    look(`token=${tokenOf(2)}; path=/`);

    expect(keptAtReload).toEqual([0]);
    expect(localStorage.getItem('portal-theme')).toBe('dark');
    expect(localStorage.getItem('user-store')).toContain('"id":2');
    document.cookie = 'token=; Max-Age=0; path=/';
    localStorage.clear();
  });

  it('goes away when the same session comes back, as after a refused invitation', () => {
    capturePinnedBusinessId(tokenOf(1));
    const onReload = vi.fn();
    render(
      <I18nextProvider i18n={i18next}>
        <BusinessMismatchPrompt onReload={onReload} />
      </I18nextProvider>
    );

    look('token=; Max-Age=0; path=/');
    expect(screen.getByRole('alertdialog')).toBeTruthy();

    look(`token=${tokenOf(1)}; path=/`);
    expect(screen.queryByRole('alertdialog')).toBeNull();
    expect(hasBusinessMismatch()).toBe(false);
    expect(onReload).not.toHaveBeenCalled();
    document.cookie = 'token=; Max-Age=0; path=/';
  });

  it('stays when the server has refused this tab in the meantime', () => {
    capturePinnedBusinessId(tokenOf(1));
    render(
      <I18nextProvider i18n={i18next}>
        <BusinessMismatchPrompt onReload={vi.fn()} />
      </I18nextProvider>
    );

    look('token=; Max-Age=0; path=/');
    notifyBusinessMismatch({
      reason: 'server_conflict',
      expectedBusinessId: '101',
      actualBusinessId: '202',
    });
    look(`token=${tokenOf(1)}; path=/`);

    expect(screen.getByRole('alertdialog')).toBeTruthy();
    document.cookie = 'token=; Max-Age=0; path=/';
  });
});
