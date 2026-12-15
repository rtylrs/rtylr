import React from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, render, screen } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';

const { flag } = vi.hoisted(() => ({ flag: { on: false } }));

vi.mock('@voxire/config', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/config')>()),
  useFeatureFlag: () => flag.on,
}));

import QuickAccessSidebar from './QuickAccessSidebar';
import { useSettingsStore } from '../stores/settingsStore';

function shiftLinks(): string[] {
  const shift = screen.getByRole('group', { name: 'Shift' });
  return Array.from(shift.querySelectorAll('a')).map((a) => a.textContent?.trim() ?? '');
}

describe('QuickAccessSidebar History link', () => {
  beforeEach(() => {
    useSettingsStore.setState({ quickAccessSidebar: true });
  });

  afterEach(cleanup);

  it('shows History after Day only while the POS Register flag is on', () => {
    flag.on = false;
    const { unmount } = render(
      <MemoryRouter>
        <QuickAccessSidebar />
      </MemoryRouter>
    );
    expect(shiftLinks()).not.toContain('History');
    unmount();

    flag.on = true;
    render(
      <MemoryRouter>
        <QuickAccessSidebar />
      </MemoryRouter>
    );
    const links = shiftLinks();
    expect(links.indexOf('History')).toBe(links.indexOf('Day') + 1);
  });
});
