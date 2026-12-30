import React from 'react';
import type { HistoryWords } from '@voxire/utils/pos-history';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '../../../shared/components/ui';
import { shownAmount, type TillLine } from './tillLine';

interface TillLineRecordProps {
  item: TillLine | null;
  words: HistoryWords;
  onClose: () => void;
}

const Row: React.FC<{ label: string; children: React.ReactNode }> = ({ label, children }) => (
  <>
    <dt className="text-[var(--dash-text-dim)]">{label}</dt>
    <dd className="min-w-0 break-words text-[var(--dash-text)]">
      <bdi className="[unicode-bidi:plaintext]">{children}</bdi>
    </dd>
  </>
);

const listClass = 'grid grid-cols-[minmax(0,2fr)_minmax(0,3fr)] gap-x-4 gap-y-2 text-sm';

/** Everything a line recorded, as the till shows it. */
export const TillLineRecord: React.FC<TillLineRecordProps> = ({ item, words, onClose }) => {
  const amount = item && shownAmount(item);
  return (
    <Dialog open={item !== null} onOpenChange={(open) => !open && onClose()}>
      {item && (
        <DialogContent className="sm:max-w-lg">
          <DialogHeader>
            <DialogTitle>{item.event}</DialogTitle>
            <DialogDescription>{words.when(item.line.createdAt)}</DialogDescription>
          </DialogHeader>
          <div className="space-y-5 px-6 pb-6">
            <dl className={listClass}>
              <Row label={item.personLabel}>{item.person}</Row>
              <Row label={words.text('location')}>{item.location}</Row>
              {item.register && <Row label={words.text('register')}>{item.register}</Row>}
              {item.about && !item.chosen && (
                <Row label={words.text('export.columns.about')}>{item.about}</Row>
              )}
              {amount && (
                <Row label={words.text('fields.amount')}>
                  <bdi dir="ltr">{amount}</bdi>
                </Row>
              )}
              {item.reason && <Row label={words.text('reason')}>{item.reason}</Row>}
              {item.line.note && <Row label={words.text('note')}>{item.line.note}</Row>}
              {item.line.correctsId && (
                <Row label={words.text('corrects')}>
                  {words.text('lineNumber', { id: item.line.correctsId })}
                </Row>
              )}
            </dl>
            {item.record.length > 0 && (
              <section aria-labelledby="till-line-record" className="space-y-2">
                <h3 id="till-line-record" className="text-sm font-semibold text-[var(--dash-text)]">
                  {words.text('record')}
                </h3>
                <dl className={listClass}>
                  {item.record.map(({ label, before, after }) => (
                    <Row key={label} label={label}>
                      {before !== null && (
                        <>
                          <del className="text-[var(--dash-text-dim)]">{before}</del>{' '}
                        </>
                      )}
                      {after}
                    </Row>
                  ))}
                </dl>
              </section>
            )}
          </div>
        </DialogContent>
      )}
    </Dialog>
  );
};
