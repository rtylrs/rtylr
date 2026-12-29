import { StrictMode, useState, type ReactNode } from 'react';
import { act, cleanup, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { GuideMarkerBase } from './GuideMarker';
import { GuideProvider } from './GuideProvider';
import { GuideRegion, useRegionHasMarkers } from './GuideRegion';
import { resetGuideCache } from './loadGuide';
import type { GuideContextValue } from './types';

const TOPIC = 'hub.account.email';
const OTHER_TOPIC = 'hub.account.phone';

let answers: Record<string, boolean[]> = {};
function Probe({ name = 'page' }: { name?: string }) {
  const hasMarkers = useRegionHasMarkers();
  (answers[name] ??= []).push(hasMarkers);
  return <output aria-label={name}>{String(hasMarkers)}</output>;
}
const answerOf = (name = 'page') => screen.getByRole('status', { name }).textContent;

function guideValue(overrides: Partial<GuideContextValue> = {}): GuideContextValue {
  return {
    enabled: true,
    dismissed: new Set(),
    revealAll: false,
    language: 'en',
    dismiss: vi.fn(),
    restore: vi.fn(),
    // Text that never arrives: a marker counts before it can draw anything.
    load: () => new Promise(() => {}),
    ...overrides,
  };
}

const withGuide = (children: ReactNode, overrides?: Partial<GuideContextValue>) => (
  <GuideProvider value={guideValue(overrides)}>{children}</GuideProvider>
);

beforeEach(() => {
  answers = {};
});
afterEach(() => {
  cleanup();
  resetGuideCache();
});

describe('useRegionHasMarkers', () => {
  it('follows the markers mounted in the region', () => {
    const page = (markers: ReactNode) =>
      withGuide(
        <GuideRegion>
          <Probe />
          {markers}
        </GuideRegion>
      );
    const view = render(page(null));
    expect(answerOf()).toBe('false');

    view.rerender(
      page([
        <GuideMarkerBase key="a" topic={TOPIC} />,
        <GuideMarkerBase key="b" topic={OTHER_TOPIC} />,
      ])
    );
    expect(answerOf()).toBe('true');

    view.rerender(page([<GuideMarkerBase key="b" topic={OTHER_TOPIC} />]));
    expect(answerOf()).toBe('true');

    view.rerender(page(null));
    expect(answerOf()).toBe('false');
  });

  it('counts a dismissed marker, which draws nothing', () => {
    const page = (dismissed: string[]) =>
      withGuide(
        <GuideRegion>
          <Probe />
          <GuideMarkerBase topic={TOPIC} />
        </GuideRegion>,
        { dismissed: new Set(dismissed) }
      );
    const view = render(page([]));
    expect(answerOf()).toBe('true');
    view.rerender(page([TOPIC]));
    expect(answerOf()).toBe('true');
  });

  it('counts no marker while the guide is turned off', () => {
    const page = (enabled: boolean) =>
      withGuide(
        <GuideRegion>
          <Probe />
          <GuideMarkerBase topic={TOPIC} />
        </GuideRegion>,
        { enabled }
      );
    const view = render(page(false));
    expect(answerOf()).toBe('false');
    view.rerender(page(true));
    expect(answerOf()).toBe('true');
    view.rerender(page(false));
    expect(answerOf()).toBe('false');
  });

  it('counts a marker only in its nearest region', () => {
    render(
      withGuide(
        <GuideRegion>
          <Probe name="page" />
          <GuideRegion>
            <Probe name="window" />
            <GuideMarkerBase topic={TOPIC} />
          </GuideRegion>
        </GuideRegion>
      )
    );
    expect(answerOf('page')).toBe('false');
    expect(answerOf('window')).toBe('true');
  });

  it('is false outside any region, where markers still work', () => {
    render(
      withGuide(
        <>
          <Probe />
          <GuideMarkerBase topic={TOPIC} />
        </>
      )
    );
    expect(answerOf()).toBe('false');
  });

  it('never turns false while one section replaces another', () => {
    const page = (section: string) =>
      withGuide(
        <GuideRegion>
          <Probe />
          <section key={section}>
            <GuideMarkerBase topic={section} />
          </section>
        </GuideRegion>
      );
    const view = render(page(TOPIC));
    answers = {};
    view.rerender(page(OTHER_TOPIC));
    expect(answers.page).not.toContain(false);
    expect(answerOf()).toBe('true');
  });

  it('keeps an exact count in StrictMode, which runs effects twice', () => {
    const page = (markers: ReactNode) => (
      <StrictMode>
        {withGuide(
          <GuideRegion>
            <Probe />
            {markers}
          </GuideRegion>
        )}
      </StrictMode>
    );
    const view = render(page(<GuideMarkerBase topic={TOPIC} />));
    expect(answerOf()).toBe('true');
    view.rerender(page(null));
    expect(answerOf()).toBe('false');
  });

  it('renders only its readers when a marker mounts', () => {
    let show: () => void = () => {};
    const pageRendered = vi.fn();
    function LateMarker() {
      const [shown, setShown] = useState(false);
      show = () => setShown(true);
      return shown ? <GuideMarkerBase topic={TOPIC} /> : null;
    }
    function Page() {
      pageRendered();
      return (
        <>
          <Probe />
          <LateMarker />
        </>
      );
    }
    render(
      withGuide(
        <GuideRegion>
          <Page />
        </GuideRegion>
      )
    );
    pageRendered.mockClear();
    act(() => show());
    expect(answerOf()).toBe('true');
    expect(pageRendered).not.toHaveBeenCalled();
  });
});

it('counts preview markers only during rollout', () => {
  const page = (showUnreleased: boolean) =>
    withGuide(
      <GuideRegion>
        <Probe />
        <GuideMarkerBase topic="flow.board" />
      </GuideRegion>,
      { showUnreleased }
    );
  const view = render(page(false));
  expect(answerOf()).toBe('false');
  view.rerender(page(true));
  expect(answerOf()).toBe('true');
  view.rerender(page(false));
  expect(answerOf()).toBe('false');
});
