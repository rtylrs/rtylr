import React from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { cleanup, render, screen } from '@testing-library/react';

const state = vi.hoisted(() => ({
  groups: [] as { id: string; name: string; min: number; max: number; modifiers: { id: string; name: string; priceDelta: number }[] }[],
}));

vi.mock('./useModifiers', () => ({
  useModifiers: () => ({ groups: state.groups, loading: false, error: null }),
}));

vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({ title, children }: { title: string; children: React.ReactNode }) => (
    <div>
      <h1>{title}</h1>
      {children}
    </div>
  ),
}));

import ModifiersScreen from './index';
import { switchLanguage } from '../../test/i18n';

describe('ModifiersScreen', () => {
  afterEach(() => {
    cleanup();
    state.groups = [];
  });

  it('shows the group range in English', () => {
    state.groups = [{ id: 'g1', name: 'Sauces', min: 0, max: 2, modifiers: [] }];
    render(<ModifiersScreen />);

    expect(screen.getByText('min 0 · max 2')).toBeTruthy();
  });

  it('renders the empty state in Arabic', async () => {
    await switchLanguage('ar');
    render(<ModifiersScreen />);

    expect(screen.getByRole('heading', { name: 'الإضافات' })).toBeTruthy();
    expect(screen.getByText('لا توجد مجموعات إضافات')).toBeTruthy();
  });
});
