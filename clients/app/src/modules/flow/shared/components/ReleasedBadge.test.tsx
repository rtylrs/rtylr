import React from 'react';
import { render, screen } from '@testing-library/react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { initTestI18n } from '../testing/i18n';

const flags = vi.hoisted(() => ({ releases: true }));
vi.mock('@voxire/config', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/config')>()),
  useFeatureFlag: (key: string) => (key === 'app.flow.releases' ? flags.releases : false),
}));

import ReleasedBadge from './ReleasedBadge';

beforeEach(async () => {
  await initTestI18n();
  flags.releases = true;
});

describe('ReleasedBadge (T-378)', () => {
  it('names a release the server calls a version', () => {
    render(<ReleasedBadge version="v1.4" releasedAt="2026-11-14T09:00:00Z" asVersion />);
    expect(screen.getByText('Released in v1.4')).toBeInTheDocument();
  });

  it('shows the date for a commit name, even one that starts with a digit', () => {
    render(<ReleasedBadge version="3f9c2a1" releasedAt="2026-11-14T09:00:00Z" asVersion={false} />);
    expect(screen.getByText('Live Nov 14')).toBeInTheDocument();
  });

  it('shows nothing before a release or with app.flow.releases off', () => {
    const { container, rerender } = render(<ReleasedBadge />);
    expect(container).toBeEmptyDOMElement();
    flags.releases = false;
    rerender(<ReleasedBadge version="v1.4" asVersion />);
    expect(container).toBeEmptyDOMElement();
  });
});
