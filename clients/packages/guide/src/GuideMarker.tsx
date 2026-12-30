import {
  useEffect,
  useId,
  useRef,
  useState,
  useSyncExternalStore,
  type FocusEvent,
  type JSX,
  type RefObject,
} from 'react';
import {
  Button,
  Dialog,
  DialogContent,
  DialogTitle,
  DialogTrigger,
  Popover,
  PopoverContent,
  PopoverTrigger,
  Tooltip,
  cn,
} from '@voxire/ui';
import { CircleHelp, ExternalLink } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import ReactMarkdown, { type Components } from 'react-markdown';
import { isPublished, isReleased } from './catalogue/released';
import { moduleOfTopic } from './catalogue/topicId';
import { guideDocsUrl } from './docsUrl';
import type { GuideTopicId } from './generated/topics';
import { useGuide } from './GuideProvider';
import { useCountedInRegion } from './GuideRegion';
import { loadCachedGuideModule, loadGuideModule } from './loadGuide';
import { ScrollingText } from './ScrollingText';
import type { GuideContextValue, GuideModuleText, GuideTopic } from './types';

const WIDE_SCREEN = '(min-width: 640px)';

const surface = {
  background: 'var(--dash-surface, #fff)',
  color: 'var(--dash-text, rgb(9, 9, 11))',
  borderColor: 'var(--dash-border, rgba(0, 0, 0, 0.08))',
};

const primaryAction = {
  background: 'var(--dash-text, rgb(9, 9, 11))',
  color: 'var(--dash-bg, #fff)',
};

const markdownComponents: Components = {
  a: ({ href, children }) => (
    <a href={href} target="_blank" rel="noopener noreferrer" className="underline">
      {children}
    </a>
  ),
};

const hasMatchMedia = () => typeof window.matchMedia === 'function';

function subscribeToWidth(onChange: () => void): () => void {
  if (!hasMatchMedia()) return () => {};
  const query = window.matchMedia(WIDE_SCREEN);
  query.addEventListener('change', onChange);
  return () => query.removeEventListener('change', onChange);
}

const isWideScreen = () => !hasMatchMedia() || window.matchMedia(WIDE_SCREEN).matches;

/**
 * The tooltip remounts the button when the pop-up closes, and Radix skips its
 * own focus return when a press on the marker closed the popover.
 */
function useFocusAfterClose(open: boolean): RefObject<HTMLButtonElement | null> {
  const button = useRef<HTMLButtonElement>(null);
  const wasOpen = useRef(false);

  useEffect(() => {
    if (wasOpen.current && !open && document.activeElement === document.body) {
      button.current?.focus({ preventScroll: true });
    }
    wasOpen.current = open;
  }, [open]);

  return button;
}

/** Undefined while loading, after a failed load, and when the module lacks the topic. */
function useTopicText(guide: GuideContextValue, topic: string): GuideTopic | undefined {
  const { language, load = loadGuideModule } = guide;
  const module = moduleOfTopic(topic);
  const key = `${language}/${module}`;
  const [loaded, setLoaded] = useState<{
    key: string;
    text: GuideModuleText;
  }>();

  useEffect(() => {
    let current = true;
    loadCachedGuideModule(load, language, module).then(
      (text) => {
        if (current) setLoaded({ key, text });
      },
      () => {
        // The page works without its guide; the next marker to mount tries again.
      }
    );
    return () => {
      current = false;
    };
  }, [key, language, load, module]);

  return loaded?.key === key ? loaded.text[topic] : undefined;
}

/**
 * Holds the keyboard position after "Got it" removes the focused marker, which
 * would otherwise send focus back to the top of the page.
 */
function FocusPlaceholder({ onBlur }: { onBlur: () => void }): JSX.Element {
  const ref = useRef<HTMLSpanElement>(null);

  useEffect(() => {
    // Lost focus goes to the page body, or to the dialog around the marker.
    if (document.activeElement?.contains(ref.current)) ref.current?.focus({ preventScroll: true });
  }, []);

  // Removed only once focus has moved on, or a surrounding dialog claims it.
  return (
    <span ref={ref} tabIndex={-1} className="sr-only" onBlur={() => window.setTimeout(onBlur)} />
  );
}

// Focus given back after a tap or mouse click must not bring the tooltip up.
function keepPointerFocusFromTooltip(event: FocusEvent<HTMLButtonElement>): void {
  if (!event.currentTarget.matches(':focus-visible')) event.stopPropagation();
}

// Focus lands on the pop-up itself, so it is read from its title down and a
// held Enter key cannot press "Got it".
function focusPopup(event: Event): void {
  if (!(event.currentTarget instanceof HTMLElement)) return;
  event.preventDefault();
  event.currentTarget.focus();
}

interface VisibleMarkerProps {
  guide: GuideContextValue;
  topic: string;
  className?: string;
  onDismiss: () => void;
}

function VisibleMarker({
  guide,
  topic,
  className,
  onDismiss,
}: VisibleMarkerProps): JSX.Element | null {
  const { t } = useTranslation();
  const id = useId();
  const [open, setOpen] = useState(false);
  const buttonRef = useFocusAfterClose(open);
  const isWide = useSyncExternalStore(subscribeToWidth, isWideScreen, () => true);
  const text = useTopicText(guide, topic);
  if (!text) return null;

  const { title, summary, body } = text;
  const summaryId = `${id}-summary`;
  const titleId = `${id}-title`;
  const bodyId = `${id}-body`;
  const isDismissed = guide.dismissed.has(topic);

  const act = () => {
    setOpen(false);
    if (isDismissed) guide.restore(topic);
    else onDismiss();
  };

  const Trigger = isWide ? PopoverTrigger : DialogTrigger;
  const marker = (
    <span className={cn('relative inline-flex align-middle', className)}>
      <Tooltip
        content={summary}
        disabled={open}
        focusable={false}
        contentClassName="text-start font-normal"
      >
        <Trigger asChild>
          <button
            ref={buttonRef}
            type="button"
            aria-label={t('guide.marker.label', { title })}
            aria-describedby={summaryId}
            onFocus={keepPointerFocusFromTooltip}
            className="relative inline-flex size-4 shrink-0 items-center justify-center rounded-full text-[color:var(--dash-text-dim,rgba(9,9,11,0.65))] before:absolute before:-inset-3.5 before:content-[''] hover:text-[color:var(--dash-text,rgb(9,9,11))] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-current"
          >
            <CircleHelp size={16} aria-hidden="true" />
          </button>
        </Trigger>
      </Tooltip>
      {/* The tooltip describes its own wrapper, not the button. `hidden` keeps
          the summary out of the name of a surrounding label. */}
      <span id={summaryId} hidden>
        {summary}
      </span>
    </span>
  );

  const details = (
    <>
      <ScrollingText id={bodyId} label={title} borderColor={surface.borderColor}>
        <ReactMarkdown components={markdownComponents}>{body}</ReactMarkdown>
      </ScrollingText>
      <div className="shrink-0">
        {isPublished(topic) && (
          <a
            href={guideDocsUrl(topic, guide.language)}
            target="_blank"
            rel="noopener noreferrer"
            aria-label={t('guide.popup.readMoreLabel')}
            className="mt-2 inline-flex min-h-11 items-center gap-1.5 text-sm font-medium underline"
          >
            {t('guide.popup.readMore')}
            <ExternalLink size={14} aria-hidden="true" className="rtl:-scale-x-100" />
          </a>
        )}
        <Button className="mt-2 h-11 w-full" style={primaryAction} onClick={act}>
          {t(isDismissed ? 'guide.popup.showAgain' : 'guide.popup.gotIt')}
        </Button>
      </div>
    </>
  );

  if (isWide) {
    return (
      <Popover open={open} onOpenChange={setOpen}>
        {marker}
        <PopoverContent
          aria-labelledby={titleId}
          aria-describedby={bodyId}
          onOpenAutoFocus={focusPopup}
          style={surface}
          className="flex max-h-[var(--radix-popover-content-available-height)] w-80 flex-col max-w-[calc(100vw-1.5rem)] overflow-y-auto rounded-xl border p-4 text-start shadow-dropdown"
        >
          <h2 id={titleId} className="shrink-0 text-base font-semibold">
            {title}
          </h2>
          {details}
        </PopoverContent>
      </Popover>
    );
  }

  return (
    <Dialog open={open} onOpenChange={setOpen}>
      {marker}
      <DialogContent
        aria-describedby={bodyId}
        onOpenAutoFocus={focusPopup}
        closeLabel={t('guide.popup.close')}
        style={surface}
        className="inset-x-0 top-auto bottom-0 flex max-h-[85dvh] flex-col max-w-none translate-x-0 translate-y-0 overflow-y-auto rounded-none rounded-t-2xl border-t pb-[max(1.5rem,env(safe-area-inset-bottom))] text-start outline-none [&>button:last-child]:end-2 [&>button:last-child]:top-3 [&>button:last-child]:flex [&>button:last-child]:size-11 [&>button:last-child]:items-center [&>button:last-child]:justify-center"
      >
        <DialogTitle className="shrink-0 pe-8">{title}</DialogTitle>
        {details}
      </DialogContent>
    </Dialog>
  );
}

export function useTopicAvailable(topic?: string): boolean {
  const guide = useGuide();
  return Boolean(topic && guide?.enabled && (guide.showUnreleased || isReleased(topic)));
}

interface GuideMarkerBaseProps {
  topic: string;
  className?: string;
}

/** `GuideMarker` with an unchecked topic id, for tests. */
export function GuideMarkerBase({ topic, className }: GuideMarkerBaseProps): JSX.Element | null {
  const guide = useGuide();
  const [holdsFocus, setHoldsFocus] = useState(false);
  // Also while dismissed: the Help button is what brings the marker back.
  const available = useTopicAvailable(topic);
  useCountedInRegion(available);
  if (!guide || !available) return null;

  if (guide.dismissed.has(topic) && !guide.revealAll) {
    return holdsFocus ? <FocusPlaceholder onBlur={() => setHoldsFocus(false)} /> : null;
  }

  return (
    <VisibleMarker
      guide={guide}
      topic={topic}
      className={className}
      onDismiss={() => {
        setHoldsFocus(!guide.revealAll);
        guide.dismiss(topic);
      }}
    />
  );
}

export const GuideMarker: (props: {
  topic: GuideTopicId;
  className?: string;
}) => JSX.Element | null = GuideMarkerBase;
