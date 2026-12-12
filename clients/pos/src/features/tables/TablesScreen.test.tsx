import React from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, render, screen } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';

const listTablesMock = vi.hoisted(() => vi.fn());
const listTableActionsMock = vi.hoisted(() => vi.fn());

vi.mock('@voxire/api', () => ({
  createOneKitClient: () => ({
    listTables: listTablesMock,
    listTableActions: listTableActionsMock,
    updateTableActionStatus: vi.fn(),
  }),
}));

vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({
    title,
    actions,
    children,
  }: {
    title: string;
    actions?: React.ReactNode;
    children: React.ReactNode;
  }) => (
    <div>
      <h1>{title}</h1>
      <div>{actions}</div>
      {children}
    </div>
  ),
}));

import TablesScreen from './index';
import { switchLanguage } from '../../test/i18n';

function renderScreen(): void {
  render(
    <MemoryRouter>
      <TablesScreen />
    </MemoryRouter>
  );
}

describe('TablesScreen', () => {
  beforeEach(() => {
    listTablesMock.mockReset();
    listTableActionsMock.mockReset();
    listTableActionsMock.mockResolvedValue({
      actions: [
        { id: '7', tableId: '4', actionType: 'request_bill', status: 'acknowledged' },
      ],
    });
  });

  afterEach(() => {
    cleanup();
  });

  it('shows the service queue in English', async () => {
    listTablesMock.mockResolvedValue({ tables: [] });
    renderScreen();

    expect(await screen.findByText('Table Service Queue (1)')).toBeTruthy();
    expect(screen.getByText('Table 4')).toBeTruthy();
    expect(screen.getByText(/Request Bill · On the way/)).toBeTruthy();
    expect(await screen.findByText('No tables configured')).toBeTruthy();
  });

  it('shows the service queue and the load failure in Arabic', async () => {
    await switchLanguage('ar');
    listTablesMock.mockRejectedValue(new Error('network'));
    renderScreen();

    expect(screen.getByRole('heading', { name: 'الطاولات' })).toBeTruthy();
    expect(await screen.findByText(/طلب الفاتورة · في الطريق/)).toBeTruthy();
    expect(screen.getByRole('region', { name: 'طلبات خدمة الطاولات' })).toBeTruthy();
    expect(await screen.findByText('تعذّر تحميل الطاولات')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'تم' })).toBeTruthy();
  });
});
