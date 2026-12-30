import React, { useEffect, useRef } from 'react';
import { createPortal } from 'react-dom';
import { useTranslation } from 'react-i18next';
import type { HistoryWords } from '@voxire/utils/pos-history';
import { exportedPerson, type ExportReport } from './exportReport';
import { shownAmount } from './tillLine';
import './print.css';

const PRINTING_CLASS = 'till-history-printing';
// The table paints a frame after it mounts. Printing before that prints nothing.
const PRINT_DELAY_MS = 150;

interface TillHistoryPrintProps {
  report: ExportReport;
  words: HistoryWords;
  /** Called once the browser's print dialog has closed. */
  onDone: () => void;
  /** Called when the browser cannot print. */
  onFail: () => void;
}

/** The exported lines on paper, or as a PDF through the browser's own dialog. */
export const TillHistoryPrint: React.FC<TillHistoryPrintProps> = ({
  report,
  words,
  onDone,
  onFail,
}) => {
  const { t, i18n } = useTranslation();
  const calls = useRef({ onDone, onFail });
  calls.current = { onDone, onFail };

  useEffect(() => {
    const root = document.documentElement;
    root.classList.add(PRINTING_CLASS);
    const finish = (): void => calls.current.onDone();
    window.addEventListener('afterprint', finish);
    const timer = window.setTimeout(() => {
      try {
        window.print();
      } catch {
        calls.current.onFail();
        return;
      }
      // Not every browser says that its dialog closed. A tap or a key does.
      window.addEventListener('pointerdown', finish);
      window.addEventListener('keydown', finish);
    }, PRINT_DELAY_MS);
    return () => {
      window.clearTimeout(timer);
      window.removeEventListener('afterprint', finish);
      window.removeEventListener('pointerdown', finish);
      window.removeEventListener('keydown', finish);
      root.classList.remove(PRINTING_CLASS);
    };
  }, []);

  const incomplete = report.incomplete && <p className="is-incomplete">{report.incomplete}</p>;
  const column = (name: string): string => t(`posHistory.export.columns.${name}`);
  return createPortal(
    <article className="till-history-print" dir={i18n.dir(i18n.language)} lang={i18n.language}>
      <h1>{report.title}</h1>
      {report.facts.map((fact) => (
        <p key={fact}>{fact}</p>
      ))}
      <p>{report.eventsNote}</p>
      {incomplete}
      <table>
        <thead>
          <tr>
            <th>{column('time')}</th>
            <th>{column('location')}</th>
            <th>{column('person')}</th>
            <th>{column('event')}</th>
            <th className="is-amount">{column('amount')}</th>
            <th>{column('reason')}</th>
            <th>{column('record')}</th>
          </tr>
        </thead>
        <tbody>
          {report.lines.map((line) => (
            <tr key={line.line.id}>
              <td>
                {words.when(line.line.createdAt)}
                <small>{words.text('lineNumber', { id: line.line.id })}</small>
              </td>
              <td>
                <bdi>{line.location}</bdi>
                {line.register && (
                  <small>
                    <bdi>{line.register}</bdi>
                  </small>
                )}
              </td>
              <td>
                <bdi>{exportedPerson(line, words)}</bdi>
              </td>
              <td>
                <bdi>{line.event}</bdi>
                {line.about && (
                  <small>
                    <bdi>{line.about}</bdi>
                  </small>
                )}
                {line.marks.length > 0 && (
                  <small>{line.marks.join(words.text('listSeparator'))}</small>
                )}
                {line.line.correctsId && (
                  <small>
                    {words.text('corrects')}:{' '}
                    {words.text('lineNumber', { id: line.line.correctsId })}
                  </small>
                )}
              </td>
              <td className="is-amount">
                <bdi dir="ltr">{shownAmount(line)}</bdi>
              </td>
              <td>
                {line.reason && <bdi>{line.reason}</bdi>}
                {line.line.note && (
                  <small>
                    <bdi>{line.line.note}</bdi>
                  </small>
                )}
              </td>
              <td>
                {line.record.map(({ label, before, after }, index) => (
                  <React.Fragment key={label}>
                    {index > 0 && '; '}
                    {before === null ? (
                      <>
                        {label}: <bdi>{after}</bdi>
                      </>
                    ) : (
                      words.text('export.changedField', { field: label, before, after })
                    )}
                  </React.Fragment>
                ))}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      {incomplete}
    </article>,
    document.body
  );
};
