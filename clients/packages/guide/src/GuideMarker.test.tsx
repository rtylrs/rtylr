import { useState } from 'react';
import { act, cleanup, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { Dialog, DialogContent, DialogTitle } from '@voxire/ui';
import { createInstance } from 'i18next';
import { I18nextProvider, initReactI18next } from 'react-i18next';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  DESKTOP_WIDTH,
  MOBILE_WIDTH,
  installMatchMedia,
  resetViewport,
  setViewportWidth,
} from '../../../app/test/viewport';
import { GuideMarkerBase } from './GuideMarker';
import { GuideProvider } from './GuideProvider';
import { resetGuideCache } from './loadGuide';
import type { GuideContextValue, GuideLoader } from './types';

const TOPIC = 'hub.account.full-name';
const SUMMARY = 'The name teammates see.';
const MARKER = { name: 'Help: Full name' };

const i18n = createInstance();
void i18n.use(initReactI18next).init({
  lng: 'en',
  initAsync: false,
  interpolation: { escapeValue: false },
  resources: {
    en: {
      translation: {
        guide: {
          marker: { label: 'Help: {{title}}' },
          popup: {
            gotIt: 'Got it',
            showAgain: 'Show this again',
            close: 'Close',
            readMore: 'Read more',
            readMoreLabel: 'Read more (opens in a new tab)',
          },
        },
      },
    },
  },
});

const loadText: GuideLoader = async () => ({
  [TOPIC]: {
    title: 'Full name',
    summary: SUMMARY,
    body: 'Shown on **tasks**. <b>raw</b> [Read the docs](https://docs.rtylr.com/account)',
  },
});

function guideValue(overrides: Partial<GuideContextValue> = {}): GuideContextValue {
  return {
    enabled: true,
    dismissed: new Set(),
    revealAll: false,
    language: 'en',
    dismiss: vi.fn(),
    restore: vi.fn(),
    load: vi.fn(loadText),
    ...overrides,
  };
}

async function renderMarkers(
  overrides: Partial<GuideContextValue> = {},
  markers = <GuideMarkerBase topic={TOPIC} />
) {
  const value = guideValue(overrides);
  // Awaited so the module text has settled, also for markers that stay hidden.
  await act(async () => {
    render(
      <I18nextProvider i18n={i18n}>
        <GuideProvider value={value}>{markers}</GuideProvider>
      </I18nextProvider>
    );
  });
  return value;
}

/** Remembers dismissals just after the press, as the portal does. */
function StatefulGuide() {
  const [dismissed, setDismissed] = useState<ReadonlySet<string>>(new Set());
  const value = guideValue({
    dismissed,
    dismiss: (id) => setTimeout(() => setDismissed(new Set([id]))),
  });
  return (
    <I18nextProvider i18n={i18n}>
      <GuideProvider value={value}>
        <button type="button">Before</button>
        <GuideMarkerBase topic={TOPIC} />
        <button type="button">After</button>
      </GuideProvider>
    </I18nextProvider>
  );
}

beforeEach(() => setViewportWidth(DESKTOP_WIDTH));

afterEach(() => {
  // Unmounted first, so resetting the viewport does not re-render a marker.
  cleanup();
  resetGuideCache();
  resetViewport();
});

describe('GuideMarker visibility', () => {
  it('renders a button named "Help: Full name" once text has loaded', async () => {
    let finish = () => {};
    const load: GuideLoader = async (language, module) => {
      await new Promise<void>((resolve) => {
        finish = resolve;
      });
      return loadText(language, module);
    };
    await renderMarkers({ load });
    expect(screen.queryByRole('button')).not.toBeInTheDocument();

    await act(async () => finish());

    expect(screen.getByRole('button', MARKER)).toHaveAttribute('type', 'button');
  });

  it('renders nothing without a provider', () => {
    const { container } = render(<GuideMarkerBase topic={TOPIC} />);
    expect(container).toBeEmptyDOMElement();
  });

  it('renders nothing when the guide is turned off', async () => {
    const { load } = await renderMarkers({ enabled: false });
    expect(screen.queryByRole('button')).not.toBeInTheDocument();
    expect(load).not.toHaveBeenCalled();
  });

  it('renders nothing for a dismissed topic, and renders it when revealAll is true', async () => {
    await renderMarkers({ dismissed: new Set([TOPIC]) });
    expect(screen.queryByRole('button')).not.toBeInTheDocument();

    await renderMarkers({ dismissed: new Set([TOPIC]), revealAll: true });
    expect(screen.getByRole('button', MARKER)).toBeInTheDocument();
  });

  it('renders nothing when the loader rejects', async () => {
    const { load } = await renderMarkers(
      { load: vi.fn<GuideLoader>().mockRejectedValue(new Error('offline')) },
      <>
        <p>Page</p>
        <GuideMarkerBase topic={TOPIC} />
      </>
    );
    expect(load).toHaveBeenCalled();
    expect(screen.getByText('Page')).toBeInTheDocument();
    expect(screen.queryByRole('button')).not.toBeInTheDocument();
  });

  it('renders nothing when the module has no entry for the topic', async () => {
    const { load } = await renderMarkers({}, <GuideMarkerBase topic="hub.account.gone" />);
    expect(load).toHaveBeenCalledWith('en', 'hub');
    expect(screen.queryByRole('button')).not.toBeInTheDocument();
  });

  it('replaces the text when the language changes, without showing the old one', async () => {
    let finishArabic = () => {};
    const load: GuideLoader = async (language) => {
      if (language === 'en') return loadText(language, 'hub');
      await new Promise<void>((resolve) => {
        finishArabic = resolve;
      });
      return {
        [TOPIC]: {
          title: 'الاسم الكامل',
          summary: 'الاسم الظاهر.',
          body: 'يظهر.',
        },
      };
    };
    const page = (language: string) => (
      <I18nextProvider i18n={i18n}>
        <GuideProvider value={guideValue({ language, load })}>
          <GuideMarkerBase topic={TOPIC} />
        </GuideProvider>
      </I18nextProvider>
    );
    const { rerender } = render(page('en'));
    expect(await screen.findByRole('button', MARKER)).toBeInTheDocument();

    rerender(page('ar'));
    expect(screen.queryByRole('button')).not.toBeInTheDocument();

    await act(async () => finishArabic());
    const marker = screen.getByRole('button', { name: 'Help: الاسم الكامل' });
    expect(marker).toHaveAccessibleDescription('الاسم الظاهر.');
  });

  it('calls the loader once for two markers in the same module', async () => {
    const { load } = await renderMarkers(
      {},
      <>
        <GuideMarkerBase topic={TOPIC} />
        <GuideMarkerBase topic={TOPIC} />
      </>
    );
    expect(screen.getAllByRole('button', MARKER)).toHaveLength(2);
    expect(load).toHaveBeenCalledTimes(1);
  });
});

describe('GuideMarker summary', () => {
  it('describes the button with the summary for assistive technology', async () => {
    await renderMarkers();
    expect(screen.getByRole('button', MARKER)).toHaveAccessibleDescription(SUMMARY);
  });

  it('shows the summary on hover, and not while the pop-up is open', async () => {
    const user = userEvent.setup();
    await renderMarkers();

    await user.hover(screen.getByRole('button', MARKER));
    expect(screen.getByRole('tooltip')).toHaveTextContent(SUMMARY);

    await user.click(screen.getByRole('button', MARKER));
    expect(screen.getByRole('dialog')).toBeInTheDocument();
    await user.hover(screen.getByRole('button', MARKER));
    expect(screen.queryByRole('tooltip')).not.toBeInTheDocument();
  });

  it('shows the summary on keyboard focus', async () => {
    const user = userEvent.setup();
    await renderMarkers();

    await user.tab();

    expect(screen.getByRole('button', MARKER)).toHaveFocus();
    expect(screen.getByRole('tooltip')).toHaveTextContent(SUMMARY);
  });
});

describe.each([
  ['popover', DESKTOP_WIDTH],
  ['bottom sheet', MOBILE_WIDTH],
])('GuideMarker pop-up as a %s', (_name, width) => {
  beforeEach(() => setViewportWidth(width));

  async function open(overrides?: Partial<GuideContextValue>) {
    const user = userEvent.setup();
    const value = await renderMarkers(overrides);
    await user.click(screen.getByRole('button', MARKER));
    return {
      user,
      value,
      popup: screen.getByRole('dialog', { name: 'Full name' }),
    };
  }

  it('opens the pop-up on click with the title and the body as formatted text', async () => {
    const { popup } = await open();

    expect(within(popup).getByRole('heading', { name: 'Full name' })).toBeInTheDocument();
    expect(within(popup).getByText('tasks').tagName).toBe('STRONG');
    expect(popup).toHaveAccessibleDescription(/^Shown on tasks/);
    expect(popup).toHaveFocus();
  });

  it('opens links in a new tab and does not render raw HTML', async () => {
    const { popup } = await open();

    const link = within(popup).getByRole('link', { name: 'Read the docs' });
    expect(link).toHaveAttribute('href', 'https://docs.rtylr.com/account');
    expect(link).toHaveAttribute('target', '_blank');
    expect(link).toHaveAttribute('rel', 'noopener noreferrer');
    expect(popup.querySelector('b')).toBeNull();
  });

  it('links to the docs section for the topic, in a new tab', async () => {
    const { popup } = await open();

    const link = within(popup).getByRole('link', {
      name: 'Read more (opens in a new tab)',
    });
    expect(link).toHaveTextContent('Read more');
    expect(link).toHaveAttribute('href', 'https://docs.rtylr.com/guide/hub/account/#full-name');
    expect(link).toHaveAttribute('target', '_blank');
    expect(link).toHaveAttribute('rel', 'noopener noreferrer');
  });

  it('keeps the marker and the pop-up when "Read more" is followed', async () => {
    const { user, value, popup } = await open();
    const link = within(popup).getByRole('link', { name: /^Read more/ });
    // Keeps the test from loading the real docs site.
    link.addEventListener('click', (event) => event.preventDefault());

    await user.click(link);

    expect(value.dismiss).not.toHaveBeenCalled();
    expect(screen.getByRole('dialog', { name: 'Full name' })).toBeInTheDocument();
    expect(screen.getByRole('button', { ...MARKER, hidden: true })).toBeInTheDocument();
  });

  it('drops script links and raw images from the body', async () => {
    const body = 'Safe [x](javascript:alert(1)) <img src=x onerror=alert(1)>';
    const { popup } = await open({
      load: async () => ({
        [TOPIC]: { title: 'Full name', summary: SUMMARY, body },
      }),
    });

    expect(popup).toHaveTextContent('Safe x');
    expect(popup.querySelector('[href^="javascript"]')).toBeNull();
    expect(popup.querySelector('img')).toBeNull();
  });

  it.each(['{Enter}', ' '])('opens from the keyboard with "%s"', async (key) => {
    const user = userEvent.setup();
    await renderMarkers();
    await user.tab();
    await user.keyboard(key);
    expect(screen.getByRole('dialog', { name: 'Full name' })).toBeInTheDocument();
  });

  it('calls dismiss with the topic id and closes when "Got it" is pressed', async () => {
    const { user, value } = await open();

    await user.click(screen.getByRole('button', { name: 'Got it' }));

    expect(value.dismiss).toHaveBeenCalledExactlyOnceWith(TOPIC);
    expect(value.restore).not.toHaveBeenCalled();
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });

  it('offers "Show this again" and calls restore for a dismissed topic under revealAll', async () => {
    const { user, value } = await open({
      dismissed: new Set([TOPIC]),
      revealAll: true,
    });
    expect(screen.queryByRole('button', { name: 'Got it' })).not.toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Show this again' }));

    expect(value.restore).toHaveBeenCalledExactlyOnceWith(TOPIC);
    expect(value.dismiss).not.toHaveBeenCalled();
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });

  it('closes on Escape and returns focus to the marker', async () => {
    const { user } = await open();

    await user.keyboard('{Escape}');

    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole('button', MARKER)).toHaveFocus());
  });

  it('returns focus to the marker when pressing it closes the pop-up', async () => {
    const { user } = await open();
    // The sheet covers the marker, so there only the popover case can be pressed.
    if (width === MOBILE_WIDTH) await user.click(screen.getByRole('button', { name: 'Close' }));
    else await user.click(screen.getByRole('button', MARKER));

    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole('button', MARKER)).toHaveFocus());
  });

  it('keeps the keyboard position when "Got it" removes the marker', async () => {
    const user = userEvent.setup();
    await act(async () => {
      render(<StatefulGuide />);
    });
    await user.click(screen.getByRole('button', MARKER));
    await user.click(screen.getByRole('button', { name: 'Got it' }));

    await waitFor(() => expect(screen.queryByRole('button', MARKER)).not.toBeInTheDocument());
    await waitFor(() => expect(document.body).not.toHaveFocus());
    await user.tab();
    expect(screen.getByRole('button', { name: 'After' })).toHaveFocus();
  });

  it('keeps the keyboard position inside a dialog, which claims lost focus', async () => {
    const user = userEvent.setup();
    await act(async () => {
      render(
        <Dialog open>
          <DialogContent aria-describedby={undefined}>
            <DialogTitle>Settings</DialogTitle>
            <StatefulGuide />
          </DialogContent>
        </Dialog>
      );
    });
    await user.click(screen.getByRole('button', MARKER));
    await user.click(screen.getByRole('button', { name: 'Got it' }));

    await waitFor(() => expect(screen.queryByRole('button', MARKER)).not.toBeInTheDocument());
    await user.tab();
    expect(screen.getByRole('button', { name: 'After' })).toHaveFocus();
  });
});

describe('GuideMarker pop-up on a changing screen', () => {
  it('offers a labelled close button in the bottom sheet only', async () => {
    const user = userEvent.setup();
    await renderMarkers();
    await user.click(screen.getByRole('button', MARKER));
    expect(screen.queryByRole('button', { name: 'Close' })).not.toBeInTheDocument();

    act(() => setViewportWidth(MOBILE_WIDTH));
    await user.click(screen.getByRole('button', { name: 'Close' }));

    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });

  it('uses the popover when matchMedia is missing', async () => {
    vi.stubGlobal('matchMedia', undefined);
    try {
      const user = userEvent.setup();
      await renderMarkers();
      await user.click(screen.getByRole('button', MARKER));
      expect(screen.getByRole('dialog', { name: 'Full name' })).toBeInTheDocument();
      expect(screen.queryByRole('button', { name: 'Close' })).not.toBeInTheDocument();
    } finally {
      vi.unstubAllGlobals();
      installMatchMedia();
    }
  });
});

/** The test DOM has no layout, so the heights and the resize signal are given here. */
function pretendLayout(contentHeight: number, areaHeight: number) {
  vi.spyOn(HTMLElement.prototype, 'scrollHeight', 'get').mockReturnValue(contentHeight);
  vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockReturnValue(areaHeight);
  vi.stubGlobal(
    'ResizeObserver',
    class {
      constructor(private readonly report: (entries: object[]) => void) {}
      observe(target: Element) {
        this.report([{ target, contentRect: target.getBoundingClientRect() }]);
      }
      unobserve() {}
      disconnect() {}
    }
  );
}

describe.each([
  ['popover', DESKTOP_WIDTH],
  ['bottom sheet', MOBILE_WIDTH],
])('GuideMarker pop-up height in the %s', (_, width) => {
  afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
    installMatchMedia();
  });

  async function openAt(contentHeight: number, areaHeight: number) {
    pretendLayout(contentHeight, areaHeight);
    act(() => setViewportWidth(width));
    const user = userEvent.setup();
    await renderMarkers();
    await user.click(screen.getByRole('button', MARKER));
    const popup = screen.getByRole('dialog', { name: 'Full name' });
    return { user, popup };
  }

  it('adds no tab stop while the whole text shows', async () => {
    const { user, popup } = await openAt(100, 100);
    expect(within(popup).queryByRole('group')).not.toBeInTheDocument();

    await user.tab();

    expect(within(popup).getByRole('link', { name: 'Read the docs' })).toHaveFocus();
  });

  it('lets the keyboard reach the text once it scrolls, apart from the actions', async () => {
    const { user, popup } = await openAt(300, 100);
    const text = within(popup).getByRole('group', { name: 'Full name' });
    expect(popup).toHaveFocus();
    expect(text).toHaveTextContent('Shown on tasks');
    expect(text).not.toContainElement(within(popup).getByRole('link', { name: /^Read more/ }));
    expect(text).not.toContainElement(within(popup).getByRole('button', { name: 'Got it' }));

    await user.tab();

    expect(text).toHaveFocus();
  });
});

it.each([false, true])(
  'loads preview text only with rollout enabled (%s)',
  async (showUnreleased) => {
    const load = vi.fn(async () => ({
      'flow.board': { title: 'Board', summary: 'Board view', body: 'Your board.' },
    }));
    await renderMarkers({ load, showUnreleased }, <GuideMarkerBase topic="flow.board" />);
    expect(load).toHaveBeenCalledTimes(showUnreleased ? 1 : 0);
    expect(Boolean(screen.queryByRole('button', { name: 'Help: Board' }))).toBe(showUnreleased);
  }
);

it('opens preview help without sending readers to an unpublished page', async () => {
  const user = userEvent.setup();
  const load = async () => ({
    'flow.board': { title: 'Board', summary: 'Board view', body: 'Your board.' },
  });
  await renderMarkers({ load, showUnreleased: true }, <GuideMarkerBase topic="flow.board" />);
  await user.click(screen.getByRole('button', { name: 'Help: Board' }));
  const popup = screen.getByRole('dialog', { name: 'Board' });
  expect(within(popup).getByText('Your board.')).toBeVisible();
  expect(within(popup).queryByRole('link', { name: /^Read more/ })).not.toBeInTheDocument();
});
