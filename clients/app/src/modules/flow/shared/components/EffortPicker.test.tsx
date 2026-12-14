import React from 'react';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import { I18nextProvider } from 'react-i18next';
import { createInstance } from 'i18next';
import EffortPicker from './EffortPicker';
import enCommon from '../../locales/en/flowCommon.json';
import enFlow from '../../locales/en/flow.json';

const i18n = createInstance();
void i18n.init({
  lng: 'en',
  resources: { en: { translation: { flowCommon: enCommon, flow: enFlow } } },
  initAsync: false,
});
const renderPicker = (element: React.ReactNode) =>
  render(<I18nextProvider i18n={i18n}>{element}</I18nextProvider>);
const customBox = () => screen.getByRole('textbox', { name: enFlow.effort.customLabel });

describe('EffortPicker custom box', () => {
  it('saves a typed effort in minutes', async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    renderPicker(<EffortPicker value={undefined} onChange={onChange} />);
    await user.type(customBox(), '90m{Enter}');
    expect(onChange).toHaveBeenCalledWith(90);
  });

  it('shows the saved value again when the save fails', async () => {
    const user = userEvent.setup();
    const onChange = vi.fn(() => Promise.reject(new Error('Unavailable')));
    renderPicker(<EffortPicker value={150} onChange={onChange} />);
    const saved = customBox();
    const before = (saved as HTMLInputElement).value;
    await user.clear(saved);
    await user.type(saved, '3h{Enter}');
    expect(onChange).toHaveBeenCalledWith(180);
    await waitFor(() => expect(customBox()).toHaveValue(before));
  });

  it('keeps a typed value once the save succeeds', async () => {
    const user = userEvent.setup();
    const onChange = vi.fn(() => Promise.resolve());
    renderPicker(<EffortPicker value={undefined} onChange={onChange} />);
    await user.type(customBox(), '3h{Enter}');
    await Promise.resolve();
    expect(customBox()).toHaveValue('3h');
  });
});
