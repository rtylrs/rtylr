import React, { useLayoutEffect, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import ConfirmModal from '../../shared/components/ConfirmModal';
import type { CurrencyCountInput } from './closeSessionWorkflow';

interface Props {
  counts: CurrencyCountInput[];
  pending: boolean;
  message?: string;
  onCancel: () => void;
  onConfirm: () => void;
}

export default function CountReview({ counts, pending, message, onCancel, onConfirm }: Props) {
  const { t } = useTranslation();
  const list = useRef<HTMLUListElement>(null);
  useLayoutEffect(() => {
    const previous = document.activeElement;
    list.current?.focus();
    return () => {
      if (previous instanceof HTMLElement) previous.focus();
    };
  }, []);
  useLayoutEffect(() => {
    const cancel = () => { if (!pending) onCancel(); };
    const escape = (event: KeyboardEvent) => { if (event.key === 'Escape') cancel(); };
    // The platform Back action closes the review on browsers supporting CloseWatcher.
    const platform: Window & { CloseWatcher?: new () => EventTarget & { destroy(): void } } = window;
    const watcher = platform.CloseWatcher ? new platform.CloseWatcher() : null;
    watcher?.addEventListener('close', cancel);
    document.addEventListener('keydown', escape);
    return () => {
      watcher?.destroy();
      document.removeEventListener('keydown', escape);
    };
  }, [pending, onCancel]);
  return (
    <ConfirmModal open message={message} title={t('closeSession.title')} pending={pending} onCancel={onCancel} onConfirm={onConfirm}>
      <ul ref={list} tabIndex={-1} className="space-y-3 text-pos-text">
        {counts.map(({ currency, minorUnits, input }) => (
          <li key={currency} className="flex flex-wrap justify-between gap-2">
            {input.trim() ? (
              <>
                <span>{t('closeSession.countedInCurrency', { currency })}</span>
                <bdi dir="ltr" className="font-semibold">{Number(input).toFixed(minorUnits)}</bdi>
              </>
            ) : t('closeSession.notCounted', { currency })}
          </li>
        ))}
      </ul>
    </ConfirmModal>
  );
}
