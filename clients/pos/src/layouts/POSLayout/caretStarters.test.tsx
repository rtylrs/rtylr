import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { useCaretStore } from '@voxire/caret';
import { MemoryRouter } from 'react-router-dom';
import { afterEach, beforeAll, expect, it, vi } from 'vitest';
import { initTestI18n, switchLanguage } from '../../test/i18n';
import POSLayout from '.';

beforeAll(initTestI18n);
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

it.each([
  ['en', ['How do I refund an order?', 'How do I hold an order?']],
  ['ar', ['كيف أسترد مبلغ طلب؟', 'كيف أعلّق طلبًا؟']],
  ['fr', ['Comment rembourser une commande ?', 'Comment mettre une commande en attente ?']],
] as const)('Caret on the till offers how-to questions (%s)', async (language, starters) => {
  await switchLanguage(language);
  const fetchMock = vi.fn().mockResolvedValue(
    new Response('data: {"type":"done"}\n\n', { headers: { 'Content-Type': 'text/event-stream' } })
  );
  vi.stubGlobal('fetch', fetchMock);
  useCaretStore.getState().newTab();
  useCaretStore.getState().open();
  render(
    <QueryClientProvider client={new QueryClient()}>
      <MemoryRouter>
        <POSLayout>till</POSLayout>
      </MemoryRouter>
    </QueryClientProvider>
  );
  const rows = [...document.querySelectorAll('.caret-hero-row')];
  expect(rows.map((row) => row.textContent)).toEqual(starters);
  expect(screen.queryByLabelText('History')).toBeNull();

  fireEvent.click(rows[0]);
  await vi.waitFor(() => expect(fetchMock).toHaveBeenCalled());
  const body = JSON.parse(fetchMock.mock.calls[0][1].body);
  expect(body).toMatchObject({ prompt: starters[0], page_context: { app: 'pos' } });
});
