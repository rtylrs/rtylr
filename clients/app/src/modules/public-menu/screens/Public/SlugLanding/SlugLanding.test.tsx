import React from 'react';
import { render, screen, fireEvent } from '@testing-library/react';
import { describe, it, expect, vi, beforeAll, beforeEach } from 'vitest';

// i18next is deliberately not mocked. An identity `t` makes an assertion and
// the component agree on a key, so neither notices the key never resolves,
// which is how this suite passed while every string on screen was a dotted
// path (rtylr#1269). The real locale files mean the copy below also proves the
// lookup.

const helmetSpy = vi.hoisted(() => vi.fn());
vi.mock('@voxire/components', () => ({
  FullScreenLoader: () => <div data-testid="fullscreen-loader" />,
  HelmetContainer: ({ title }: { title: string }) => {
    helmetSpy(title);
    return <title>{title}</title>;
  },
}));

const backSpy = vi.hoisted(() => vi.fn());
const navigateSpy = vi.hoisted(() => vi.fn());
vi.mock('@tanstack/react-router', () => ({
  useParams: () => ({ slug: 'acme' }),
  useNavigate: () => navigateSpy,
  useRouter: () => ({ history: { back: backSpy } }),
  Link: ({ children, to }: { children?: React.ReactNode; to?: string }) => (
    <a href={to}>{children}</a>
  ),
}));

const businessQuery = vi.hoisted(() => ({
  data: undefined as unknown,
  isLoading: false,
  isError: true,
}));
vi.mock('../../../shared/hooks/usePublicMenu', () => ({
  usePublicBusinessBySlug: () => businessQuery,
}));

vi.mock('../Menu/Menu', () => ({
  default: () => null,
}));

import SlugLanding from './SlugLanding';
import { initTestI18n } from '../../../shared/testing/i18n';

beforeAll(async () => {
  await initTestI18n('en');
});

describe('SlugLanding business-not-found state', () => {
  beforeEach(() => {
    backSpy.mockClear();
    navigateSpy.mockClear();
    helmetSpy.mockClear();
    businessQuery.data = undefined;
    businessQuery.isLoading = false;
    businessQuery.isError = true;
  });

  it('shows the shared EmptyState and goes back on the CTA', () => {
    render(<SlugLanding />);

    expect(screen.getByText('Business not found')).toBeInTheDocument();
    expect(
      screen.getByText(/The link \"\/acme\" doesn't match any active business/)
    ).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'Go back' }));

    expect(backSpy).toHaveBeenCalledTimes(1);
  });
});

describe('SlugLanding loading state', () => {
  beforeEach(() => {
    backSpy.mockClear();
    navigateSpy.mockClear();
    businessQuery.isError = false;
    businessQuery.isLoading = true;
    businessQuery.data = undefined;
  });

  it('renders FullScreenLoader while query is loading', () => {
    render(<SlugLanding />);
    expect(screen.getByTestId('fullscreen-loader')).toBeInTheDocument();
  });

  it('renders FullScreenLoader when data is undefined', () => {
    businessQuery.isLoading = false;
    businessQuery.data = undefined;
    render(<SlugLanding />);
    expect(screen.getByTestId('fullscreen-loader')).toBeInTheDocument();
  });
});

describe('SlugLanding location picker', () => {
  beforeEach(() => {
    backSpy.mockClear();
    navigateSpy.mockClear();
    helmetSpy.mockClear();
    businessQuery.isError = false;
    businessQuery.isLoading = false;
  });

  it('auto-redirects when there is exactly one location with a slug', () => {
    businessQuery.data = {
      business: { id: 1, name: 'Acme Diner', logoUrl: '', currency: 'USD', timezone: 'UTC' },
      locations: [
        { id: 5, name: 'Downtown', slug: 'downtown', address: '1 Main St', timezone: 'UTC' },
      ],
    };

    render(<SlugLanding />);

    expect(navigateSpy).toHaveBeenCalledWith({
      to: '/acme/menu/downtown',
      replace: true,
    });
  });

  it('opens the business menu instead of a dead card when the only location has no slug', () => {
    businessQuery.data = {
      business: { id: 1, name: 'Acme Diner', logoUrl: '', currency: 'USD', timezone: 'UTC' },
      locations: [{ id: 5, name: 'Downtown', slug: '', address: '1 Main St', timezone: 'UTC' }],
    };

    render(<SlugLanding />);

    expect(navigateSpy).toHaveBeenCalledWith({ to: '/b/1/menu', replace: true });
    expect(screen.queryByRole('link', { name: /Downtown/ })).not.toBeInTheDocument();
  });

  it('shows one card per place and every card opens that place menu', () => {
    businessQuery.data = {
      business: { id: 1, name: 'Acme Diner', logoUrl: '', currency: 'USD', timezone: 'UTC' },
      locations: [
        { id: 1, name: 'Hamra', slug: '', address: '', timezone: 'UTC' },
        { id: 2, name: 'Achrafieh', slug: '', address: '', timezone: 'UTC' },
        { id: 3, name: 'Jbeil', slug: '', address: '', timezone: 'UTC' },
        { id: 11, name: 'Hamra', slug: 'hamra', address: '', timezone: 'UTC' },
        { id: 12, name: 'Achrafieh', slug: 'achrafieh', address: '', timezone: 'UTC' },
        { id: 13, name: 'Jbeil', slug: 'jbeil', address: '', timezone: 'UTC' },
        { id: 14, name: 'Jbeil again', slug: 'Jbeil', address: '', timezone: 'UTC' },
      ],
    };

    render(<SlugLanding />);

    const hrefs = screen.getAllByRole('link').map((link) => link.getAttribute('href'));
    expect(hrefs).toEqual(['/acme/menu/hamra', '/acme/menu/achrafieh', '/acme/menu/jbeil']);
    expect(navigateSpy).not.toHaveBeenCalled();
  });

  it('prompts for a location and lists the active ones', () => {
    businessQuery.data = {
      business: {
        id: 1,
        name: 'Acme Diner',
        logoUrl: 'https://example.com/logo.png',
        currency: 'USD',
        timezone: 'UTC',
      },
      locations: [
        { id: 5, name: 'Downtown', slug: 'downtown', address: '1 Main St', timezone: 'UTC' },
        { id: 6, name: 'Harbour', slug: 'harbour', address: '', timezone: 'UTC' },
      ],
    };

    render(<SlugLanding />);

    expect(screen.getByText('Pick a location to see its menu')).toBeInTheDocument();
    expect(screen.getByText('Downtown')).toBeInTheDocument();
    expect(screen.getByText('Harbour')).toBeInTheDocument();
    expect(screen.getByText('1 Main St')).toBeInTheDocument();

    const logo = screen.getByRole('img', { name: 'Acme Diner' });
    expect(logo).toHaveAttribute('src', 'https://example.com/logo.png');

    expect(helmetSpy).toHaveBeenCalledWith('Locations · rtylr');
  });

  it('redirects directly to the business menu when there are no active locations', () => {
    businessQuery.data = {
      business: { id: 1, name: 'Acme Diner', logoUrl: '', currency: 'USD', timezone: 'UTC' },
      locations: [],
    };

    render(<SlugLanding />);

    expect(navigateSpy).toHaveBeenCalledWith({
      to: '/b/1/menu',
      replace: true,
    });
  });

  it('says so when a business has no active location and no numeric id', () => {
    businessQuery.data = {
      business: { id: 0, name: 'Acme Diner', logoUrl: '', currency: 'USD', timezone: 'UTC' },
      locations: [],
    };

    render(<SlugLanding />);

    expect(screen.getByText('No active locations yet.')).toBeInTheDocument();
  });
});
