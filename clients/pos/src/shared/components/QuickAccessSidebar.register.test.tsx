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

function renderSidebar() {
  render(
    <MemoryRouter>
      <QuickAccessSidebar />
    </MemoryRouter>,
  );
}

describe('QuickAccessSidebar Register link', () => {
  beforeEach(() => {
    useSettingsStore.setState((s) => ({
      quickAccessSidebar: true,
      features: { ...s.features, cashDrawer: true },
    }));
  });

  afterEach(cleanup);

  it('links Cash while the POS Register flag is off', () => {
    flag.on = false;
    renderSidebar();
    expect(screen.getByRole('link', { name: 'Cash' }).getAttribute('href')).toBe('/cash-drop');
    expect(screen.queryByRole('link', { name: 'Register' })).toBeNull();
  });

  it('links Register in place of Cash while the flag is on', () => {
    flag.on = true;
    renderSidebar();
    expect(screen.getByRole('link', { name: 'Register' }).getAttribute('href')).toBe('/register');
    expect(screen.queryByRole('link', { name: 'Cash' })).toBeNull();
  });

  it('shows neither while the business has no cash drawer', () => {
    flag.on = true;
    useSettingsStore.setState((s) => ({ features: { ...s.features, cashDrawer: false } }));
    renderSidebar();
    expect(screen.queryByRole('link', { name: 'Register' })).toBeNull();
    expect(screen.queryByRole('link', { name: 'Cash' })).toBeNull();
  });
});
