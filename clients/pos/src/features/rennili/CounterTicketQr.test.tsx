import { render, within } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { switchLanguage } from '../../test/i18n';
import CounterTicketQr from './CounterTicketQr';
import { PRINTED_QR_CAPTION } from './printedQr';

vi.mock('qrcode', () => ({ default: { toCanvas: vi.fn(() => Promise.resolve()) } }));

describe('CounterTicketQr', () => {
  it('tells the counter customer what the code does', () => {
    const view = within(render(<CounterTicketQr url="https://rennili.example/t/abc" />).container);
    expect(view.getByText('Scan to get a ring when your order is ready')).toBeTruthy();
    expect(view.getByRole('img', { name: 'Rennili QR code' })).toBeTruthy();
  });

  it('shows the on-screen caption in Arabic while the printed caption stays English', async () => {
    await switchLanguage('ar');
    const view = within(render(<CounterTicketQr url="https://rennili.example/t/abc" />).container);
    expect(view.getByText('امسح الرمز ليرنّ هاتفك عندما يصبح طلبك جاهزًا')).toBeTruthy();
    expect(view.getByRole('img', { name: 'رمز QR من Rennili' })).toBeTruthy();
    expect(PRINTED_QR_CAPTION).toBe('Scan for a ring when your order is ready');
  });
});
