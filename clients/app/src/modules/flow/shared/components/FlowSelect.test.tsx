import React from 'react';
import { render, screen, fireEvent, waitFor, within } from '@testing-library/react';
import { describe, it, expect, vi } from 'vitest';
import FlowSelect from './FlowSelect';
import { chooseFlowOption, flowSelectTrigger } from '../../../../../test/flowSelect';

const options = [
  { value: 'urgent', label: 'Urgent' },
  { value: 'high', label: 'High' },
  { value: 'low', label: 'Low' },
];

const renderSelect = (props: Partial<React.ComponentProps<typeof FlowSelect>> = {}) => {
  const onChange = vi.fn();
  render(
    <FlowSelect label="Priority" value="high" options={options} onChange={onChange} {...props} />
  );
  return onChange;
};

describe('FlowSelect', () => {
  it('names the control after its label and exposes the current value', () => {
    renderSelect();
    expect(flowSelectTrigger('Priority')).toHaveAccessibleName('Priority: High');
  });

  it('opens on pointer down and reports the chosen value', async () => {
    const onChange = renderSelect();
    await chooseFlowOption('Priority', 'Urgent');
    expect(onChange).toHaveBeenCalledExactlyOnceWith('urgent');
  });

  it('marks the current option and does not report re-selecting it', async () => {
    const onChange = renderSelect();
    fireEvent.pointerDown(flowSelectTrigger('Priority'), { button: 0, ctrlKey: false });
    const current = await screen.findByRole('menuitem', { name: 'High' });
    expect(current).toHaveAttribute('aria-current', 'true');
    fireEvent.click(current);
    expect(onChange).not.toHaveBeenCalled();
  });

  it('does not open when disabled', () => {
    renderSelect({ disabled: true });
    const trigger = flowSelectTrigger('Priority');
    expect(trigger).toBeDisabled();
    fireEvent.pointerDown(trigger, { button: 0, ctrlKey: false });
    expect(screen.queryByRole('menu')).not.toBeInTheDocument();
  });

  it('falls back to the placeholder when no option matches', () => {
    renderSelect({ value: '', placeholder: 'Pick one' });
    expect(flowSelectTrigger('Priority')).toHaveAccessibleName('Priority: Pick one');
  });

  describe('with a prefix on its options', () => {
    const parents = [
      { value: '', label: 'No parent' },
      { value: '7', prefix: 'OPS-2', label: 'Sign the lease' },
      { value: '8', prefix: 'OPS-31', label: 'حجز موعد التفتيش' },
    ];
    const openParents = async (value: string) => {
      renderSelect({ label: 'Parent', value, options: parents });
      fireEvent.pointerDown(flowSelectTrigger('Parent'), { button: 0, ctrlKey: false });
      return screen.findByRole('menu');
    };

    it('reads the prefix and the label together on the trigger, and draws them apart', () => {
      renderSelect({ label: 'Parent', value: '8', options: parents });
      const trigger = flowSelectTrigger('Parent');
      expect(trigger).toHaveAccessibleName('Parent: OPS-31 حجز موعد التفتيش');
      expect(within(trigger).getByText('OPS-31')).toHaveAttribute('dir', 'ltr');
      expect(within(trigger).getByText('حجز موعد التفتيش')).toHaveAttribute('dir', 'auto');
    });

    it('leaves the trigger of an option with no prefix as one plain line', () => {
      renderSelect({ label: 'Parent', value: '', options: parents });
      const line = within(flowSelectTrigger('Parent')).getByText('No parent');
      expect(line).not.toHaveAttribute('dir');
      expect(line).toHaveClass('min-w-0', 'flex-1', 'truncate', { exact: true });
    });

    it('names each option by its prefix and label, and draws them apart', async () => {
      await openParents('');
      const option = screen.getByRole('menuitem', { name: 'OPS-31 حجز موعد التفتيش' });
      expect(screen.getByText('OPS-31')).toHaveAttribute('dir', 'ltr');
      expect(screen.getByText('حجز موعد التفتيش')).toHaveAttribute('dir', 'auto');
      expect(option).toContainElement(screen.getByText('OPS-31'));
    });

    it('finds an option by typing its prefix, then on into its label', async () => {
      const menu = await openParents('');
      for (const key of 'ops-3') fireEvent.keyDown(menu, { key });
      // Radix moves focus to the match on the next tick.
      await waitFor(() => expect(screen.getByRole('menuitem', { name: /^OPS-31/ })).toHaveFocus());
    });

    it('tells two options with the same prefix start apart by the label', async () => {
      renderSelect({
        label: 'Parent',
        value: '',
        options: [
          { value: '1', prefix: 'OPS-2', label: 'Sign the lease' },
          { value: '2', prefix: 'OPS-2', label: 'Train the team' },
        ],
      });
      fireEvent.pointerDown(flowSelectTrigger('Parent'), { button: 0, ctrlKey: false });
      const menu = await screen.findByRole('menu');
      for (const key of 'ops-2 t') fireEvent.keyDown(menu, { key });
      await waitFor(() =>
        expect(screen.getByRole('menuitem', { name: 'OPS-2 Train the team' })).toHaveFocus()
      );
    });
  });
});
