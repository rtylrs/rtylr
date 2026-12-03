import React from 'react';
import { render, screen } from '@testing-library/react';
import { describe, it, expect, vi } from 'vitest';

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string, opts?: Record<string, string>) =>
      `${key}|${opts?.version ?? opts?.date ?? ''}`,
    i18n: { language: 'en-US' },
  }),
}));

import ReleasedBadge from './ReleasedBadge';

describe('ReleasedBadge (T-378)', () => {
  it('names a version release', () => {
    render(<ReleasedBadge version="v1.4" releasedAt="2026-11-14T09:00:00Z" />);
    expect(screen.getByText('flow.releases.badgeVersion|v1.4')).toBeInTheDocument();
  });

  it('shows the date for a release named after a commit', () => {
    render(<ReleasedBadge version="abcdef1" releasedAt="2026-11-14T09:00:00Z" />);
    expect(screen.getByText('flow.releases.badgeLive|Nov 14')).toBeInTheDocument();
  });

  it('shows nothing before a release', () => {
    const { container } = render(<ReleasedBadge />);
    expect(container).toBeEmptyDOMElement();
  });
});
