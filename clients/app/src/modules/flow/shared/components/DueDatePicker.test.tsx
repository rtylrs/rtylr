import React from 'react';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { DueDatePicker } from './DueDatePicker';

import { I18nextProvider } from 'react-i18next';
import { createInstance } from 'i18next';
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

describe('DueDatePicker clear control', () => {
  it('renders the clear control as a real button with an aria-label', () => {
    renderPicker(<DueDatePicker value="2026-08-10" onChange={vi.fn()} />);

    const clearButton = screen.getByRole('button', { name: enCommon.datePicker.clearDate });
    expect(clearButton.tagName).toBe('BUTTON');
    expect(clearButton).toHaveAttribute('type', 'button');
  });

  it('is not nested inside the toggle button', () => {
    renderPicker(<DueDatePicker value="2026-08-10" onChange={vi.fn()} />);

    const [toggleButton, clearButton] = screen.getAllByRole('button');
    expect(clearButton).toBe(screen.getByRole('button', { name: enCommon.datePicker.clearDate }));
    expect(clearButton).not.toBe(toggleButton);
    expect(toggleButton.contains(clearButton)).toBe(false);
  });

  it('is reachable via Tab and operable via keyboard alone', async () => {
    const user = userEvent.setup();
    const handleChange = vi.fn();
    renderPicker(<DueDatePicker value="2026-08-10" onChange={handleChange} />);

    const [toggleButton] = screen.getAllByRole('button');
    await user.tab();
    expect(toggleButton).toHaveFocus();

    await user.tab();
    const clearButton = screen.getByRole('button', { name: enCommon.datePicker.clearDate });
    expect(clearButton).toHaveFocus();

    await user.keyboard('{Enter}');
    expect(handleChange).toHaveBeenCalledWith('');
  });

  it('does not render the clear control when there is no value', () => {
    renderPicker(<DueDatePicker value="" onChange={vi.fn()} />);

    expect(
      screen.queryByRole('button', { name: enCommon.datePicker.clearDate })
    ).not.toBeInTheDocument();
  });

  it('does not render the clear control when disabled', () => {
    renderPicker(<DueDatePicker value="2026-08-10" onChange={vi.fn()} disabled />);

    expect(
      screen.queryByRole('button', { name: enCommon.datePicker.clearDate })
    ).not.toBeInTheDocument();
  });

  it('closes with Escape and restores focus to the trigger', async () => {
    const user = userEvent.setup();
    renderPicker(<DueDatePicker onChange={vi.fn()} />);
    const trigger = screen.getByRole('button', { name: enCommon.datePicker.setDate });
    await user.click(trigger);
    expect(screen.getByRole('dialog')).toBeVisible();
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(trigger).toHaveFocus();
  });

  it('selects a shortcut, closes the picker and returns focus', async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    renderPicker(<DueDatePicker onChange={onChange} />);
    const trigger = screen.getByRole('button', { name: enCommon.datePicker.setDate });
    await user.click(trigger);
    await user.click(screen.getByRole('button', { name: enCommon.datePicker.today, exact: true }));
    const now = new Date();
    const today = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}-${String(now.getDate()).padStart(2, '0')}`;
    expect(onChange).toHaveBeenCalledWith(today);
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(trigger).toHaveFocus();
  });

  it('dismisses on an outside click', async () => {
    const user = userEvent.setup();
    renderPicker(
      <>
        <DueDatePicker onChange={vi.fn()} />
        <button>Outside</button>
      </>
    );
    await user.click(screen.getByRole('button', { name: enCommon.datePicker.setDate }));
    await user.click(screen.getByRole('button', { name: 'Outside' }));
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });

  it('opens the date picker when clicking anywhere on the toggle button, not just the text node', async () => {
    const user = userEvent.setup();
    renderPicker(<DueDatePicker value="2026-08-10" onChange={vi.fn()} />);

    const [toggleButton] = screen.getAllByRole('button');
    await user.click(toggleButton);

    expect(screen.getByText(enCommon.datePicker.today)).toBeInTheDocument();
  });
});

describe('DueDatePicker typed date (T-348)', () => {
  // Only Date is faked so user-event's timers stay real. Mid-December, so a
  // yearless 20/12 lands this year and a past date is easy to name.
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ['Date'] });
    vi.setSystemTime(new Date(2026, 11, 14, 12, 0, 0));
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  const openPicker = async (props: Partial<React.ComponentProps<typeof DueDatePicker>> = {}) => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    renderPicker(<DueDatePicker onChange={onChange} {...props} />);
    const trigger = screen.getByRole('button', { name: enCommon.datePicker.setDate });
    await user.click(trigger);
    const input = screen.getByRole('textbox', { name: enCommon.datePicker.typeLabel });
    return { user, onChange, trigger, input };
  };

  it('focuses the text box on open, and Enter sets the typed date', async () => {
    const { user, onChange, trigger, input } = await openPicker();
    expect(input).toHaveFocus();
    await user.keyboard('20 Dec{Enter}');
    expect(onChange).toHaveBeenCalledWith('2026-12-20');
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(trigger).toHaveFocus();
  });

  it('reads a relative date', async () => {
    const { user, onChange } = await openPicker();
    await user.keyboard('+3d{Enter}');
    expect(onChange).toHaveBeenLastCalledWith('2026-12-17');
  });

  it('keeps the picker open with an error for text it cannot read', async () => {
    const { user, onChange, input } = await openPicker();
    await user.keyboard('someday{Enter}');
    expect(onChange).not.toHaveBeenCalled();
    expect(screen.getByRole('alert')).toHaveTextContent(enCommon.datePicker.typeInvalid);
    expect(input).toHaveAttribute('aria-invalid', 'true');

    await user.type(input, 'x');
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
  });

  it('refuses a past due date', async () => {
    const due = await openPicker();
    await due.user.keyboard('2026-12-01{Enter}');
    expect(due.onChange).not.toHaveBeenCalled();
    expect(screen.getByRole('alert')).toHaveTextContent(enCommon.datePicker.typePast);
  });

  it('allows a past date when overdue tinting is off', async () => {
    const { user, onChange } = await openPicker({ showOverdue: false });
    await user.keyboard('2026-12-01{Enter}');
    expect(onChange).toHaveBeenCalledWith('2026-12-01');
  });

  it('reads a yearless start date as this year, not next', async () => {
    const { user, onChange } = await openPicker({ showOverdue: false });
    await user.keyboard('10/12{Enter}');
    expect(onChange).toHaveBeenCalledWith('2026-12-10');
  });

  it('clears a half-typed date when the picker is reopened', async () => {
    const { user, trigger, input } = await openPicker();
    await user.type(input, '20/1');
    await user.keyboard('{Escape}');
    await user.click(trigger);
    expect(screen.getByRole('textbox', { name: enCommon.datePicker.typeLabel })).toHaveValue('');
  });
});
