import { useEffect, useState, type JSX, type ReactNode } from 'react';

interface Overflow {
  height: number;
  scrolls: boolean;
  more: boolean;
}

function measureOverflow(area: HTMLElement, content: HTMLElement): Overflow {
  return {
    height: content.offsetHeight,
    scrolls: area.scrollHeight > area.clientHeight + 1,
    more: area.scrollHeight - area.scrollTop - area.clientHeight > 1,
  };
}

interface ScrollingTextProps {
  id: string;
  /** Names the area while it scrolls and takes focus. */
  label: string;
  borderColor: string;
  children: ReactNode;
}

/**
 * The part of a pop-up that gives up height when the whole does not fit. It
 * keeps a few lines, or all of a shorter text, so the pop-up scrolls past that.
 */
export function ScrollingText({
  id,
  label,
  borderColor,
  children,
}: ScrollingTextProps): JSX.Element {
  const [area, setArea] = useState<HTMLDivElement | null>(null);
  const [content, setContent] = useState<HTMLDivElement | null>(null);
  const [overflow, setOverflow] = useState<Overflow>({
    height: 0,
    scrolls: false,
    more: false,
  });
  const { height, scrolls, more } = overflow;

  const measure = () => {
    if (area && content) setOverflow(measureOverflow(area, content));
  };

  useEffect(() => {
    if (!area || !content) return;
    const observer = new ResizeObserver(() => setOverflow(measureOverflow(area, content)));
    observer.observe(area);
    observer.observe(content);
    return () => observer.disconnect();
  }, [area, content]);

  return (
    // Safari does not focus a scrolling box by itself, hence the tab stop.
    <div
      ref={setArea}
      role={scrolls ? 'group' : undefined}
      aria-label={scrolls ? label : undefined}
      tabIndex={scrolls ? 0 : undefined}
      onScroll={measure}
      style={{
        minHeight: height ? `min(6rem, ${height}px)` : undefined,
        borderColor,
      }}
      className={`-mx-1 mt-2 overflow-y-auto px-1 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-current${more ? ' border-b' : ''}`}
    >
      <div
        ref={setContent}
        id={id}
        className="space-y-2 text-sm leading-relaxed break-words [&_ol]:list-decimal [&_ol]:ps-5 [&_ul]:list-disc [&_ul]:ps-5"
      >
        {children}
      </div>
    </div>
  );
}
