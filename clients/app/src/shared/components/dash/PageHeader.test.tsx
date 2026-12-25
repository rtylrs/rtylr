import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { PageHeader } from './PageHeader';

afterEach(cleanup);

describe('PageHeader', () => {
  it('keeps an adornment out of the heading name', () => {
    render(<PageHeader title="Account" titleAdornment={<button type="button">Help</button>} />);

    expect(screen.getByRole('heading', { level: 1 })).toHaveAccessibleName('Account');
    expect(screen.getByRole('button', { name: 'Help' })).toBeInTheDocument();
  });

  it('adds nothing around the heading without an adornment', () => {
    const { container } = render(<PageHeader title="Account" description="Your details" />);

    expect(container.innerHTML).toBe(
      '<header class="portal-page-header"><div class="min-w-0"><h1>Account</h1><p>Your details</p></div></header>'
    );
  });
});
