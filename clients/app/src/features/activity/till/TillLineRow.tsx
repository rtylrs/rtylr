import React from 'react';
import type { HistoryWords, LineBadge } from '@voxire/utils/pos-history';
import { Badge } from '../../../shared/components/ui';
import { shownAmount, type TillLine } from './tillLine';

/** Marks that ask a manager to look. */
const ATTENTION: ReadonlySet<LineBadge> = new Set(['flagged', 'rate', 'override', 'kitchen']);

interface TillLineRowProps {
  item: TillLine;
  words: HistoryWords;
  onOpen: () => void;
}

export const TillLineRow: React.FC<TillLineRowProps> = ({ item, words, onOpen }) => {
  const { line, summary } = item;
  const amount = shownAmount(item);
  const details = [
    item.location,
    // The headline of a refused PIN already says whose it was.
    item.chosen ? null : item.listedPerson,
    item.register,
    item.reason ? words.text('reasonInline', { reason: item.reason }) : null,
    // A drop has no reason, and Other says nothing without its note.
    !item.reason || (line.reason ?? summary.reason) === 'other' ? line.note : null,
  ].filter((part): part is string => Boolean(part));
  return (
    <button
      type="button"
      onClick={onOpen}
      className="w-full min-h-11 rounded-lg px-3 py-3 text-start transition-colors hover:bg-[var(--dash-hover)] focus-visible:outline-2 focus-visible:outline-[var(--dash-border-focus)]"
    >
      <span className="flex items-baseline justify-between gap-3">
        <span
          className="min-w-0 break-words text-sm font-medium text-[var(--dash-text)]"
          dir="auto"
        >
          {item.event}
          {item.about && (
            <>
              {' \u00b7 '}
              <bdi className="[unicode-bidi:plaintext]">{item.about}</bdi>
            </>
          )}
        </span>
        {amount !== null && (
          <span
            dir="ltr"
            className="shrink-0 text-sm font-semibold tabular-nums text-[var(--dash-text)]"
          >
            {amount}
          </span>
        )}
      </span>
      <span className="mt-1 flex flex-wrap items-center gap-x-1 text-xs text-[var(--dash-text-dim)]">
        {details.map((part, index) => (
          <React.Fragment key={`${index}-${part}`}>
            <span dir="auto" className="min-w-0 break-words">
              {part}
            </span>
            <span aria-hidden="true">·</span>
          </React.Fragment>
        ))}
        <time dateTime={line.createdAt}>{words.when(line.createdAt)}</time>
      </span>
      {item.marks.length > 0 && (
        <span className="mt-2 flex flex-wrap gap-1.5">
          {item.marks.map((mark, index) => (
            <Badge
              key={mark}
              variant={ATTENTION.has(summary.badges[index]) ? 'warning' : 'outline'}
            >
              {mark}
            </Badge>
          ))}
        </span>
      )}
    </button>
  );
};
