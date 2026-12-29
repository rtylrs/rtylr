import { GuideBeside } from '../../components/GuideBeside';
import React, { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { X } from 'lucide-react';
import { toast } from 'sonner';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '../../components/ui';
import {
  MAX_IMPORTANT,
  MAX_KEYWORDS,
  useImportantPeople,
  useNotificationKeywords,
  useSetImportantPeople,
  useSetNotificationKeywords,
} from '../../hooks/queries/useNotificationTargeting';

const fold = (value: string) => value.trim().replace(/\s+/g, ' ');

/** Words and phrases the person wants to hear about. */
export function KeywordsCard() {
  const { t } = useTranslation();
  const { data: keywords = [] } = useNotificationKeywords();
  const save = useSetNotificationKeywords();
  const [draft, setDraft] = useState('');
  const [error, setError] = useState('');

  const update = (next: string[]) =>
    save.mutate(next, { onError: () => toast.error(t('notifications.settings.saveFailed')) });

  const add = () => {
    const word = fold(draft);
    const length = [...word].length;
    if (length < 2) return setError(t('notifications.settings.keywords.tooShort'));
    if (length > 60) return setError(t('notifications.settings.keywords.tooLong'));
    if (keywords.some((k) => k.toLocaleLowerCase() === word.toLocaleLowerCase())) {
      return setError(t('notifications.settings.keywords.duplicate'));
    }
    if (keywords.length >= MAX_KEYWORDS) {
      return setError(t('notifications.settings.keywords.limit', { n: MAX_KEYWORDS }));
    }
    update([...keywords, word]);
    setDraft('');
    setError('');
  };

  return (
    <Card>
      <CardHeader>
        <GuideBeside guide="hub.notification-settings.keywords">
          <CardTitle>{t('notifications.settings.keywords.title')}</CardTitle>
        </GuideBeside>
        <CardDescription>{t('notifications.settings.keywords.description')}</CardDescription>
      </CardHeader>
      <CardContent className="pt-0 space-y-3">
        <form
          className="notif-chip-form"
          onSubmit={(event) => {
            event.preventDefault();
            add();
          }}
        >
          <label className="sr-only" htmlFor="notif-keyword-input">
            {t('notifications.settings.keywords.placeholder')}
          </label>
          <input
            id="notif-keyword-input"
            className="notif-time"
            value={draft}
            maxLength={60}
            placeholder={t('notifications.settings.keywords.placeholder')}
            aria-invalid={error ? true : undefined}
            aria-describedby="notif-keyword-help"
            onChange={(event) => {
              setDraft(event.target.value);
              setError('');
            }}
          />
          <button type="submit" className="notif-chip-add" disabled={!draft.trim()}>
            {t('notifications.settings.keywords.add')}
          </button>
        </form>
        <p id="notif-keyword-help" className={error ? 'notif-time-error' : 'notif-grid-desc'}>
          {error ||
            t('notifications.settings.keywords.count', { n: keywords.length, max: MAX_KEYWORDS })}
        </p>
        {keywords.length > 0 && (
          <ul className="notif-chips" aria-label={t('notifications.settings.keywords.title')}>
            {keywords.map((word) => (
              <li key={word}>
                <bdi>{word}</bdi>
                <button
                  type="button"
                  aria-label={t('notifications.settings.keywords.remove', { word })}
                  onClick={() => update(keywords.filter((k) => k !== word))}
                >
                  <X size={13} aria-hidden="true" />
                </button>
              </li>
            ))}
          </ul>
        )}
      </CardContent>
    </Card>
  );
}

/** People whose assignments and mentions get through quiet hours and a pause. */
export function ImportantPeopleCard() {
  const { t } = useTranslation();
  const { data } = useImportantPeople();
  const save = useSetImportantPeople();
  const chosen = data?.chosen ?? [];
  const people = data?.people ?? [];
  const nameOf = (id: string) => people.find((p) => p.id === id)?.name ?? '';
  const left = people.filter((p) => !chosen.includes(p.id));
  const full = chosen.length >= MAX_IMPORTANT;

  const update = (next: string[]) =>
    save.mutate(next, { onError: () => toast.error(t('notifications.settings.saveFailed')) });

  return (
    <Card>
      <CardHeader>
        <GuideBeside guide="hub.notification-settings.people">
          <CardTitle>{t('notifications.settings.important.title')}</CardTitle>
        </GuideBeside>
        <CardDescription>{t('notifications.settings.important.description')}</CardDescription>
      </CardHeader>
      <CardContent className="pt-0 space-y-3">
        <label className="sr-only" htmlFor="notif-important-add">
          {t('notifications.settings.important.add')}
        </label>
        <select
          id="notif-important-add"
          className="notif-filter-select"
          value=""
          disabled={full || left.length === 0}
          onChange={(event) => event.target.value && update([...chosen, event.target.value])}
        >
          <option value="">
            {full
              ? t('notifications.settings.important.limit', { n: MAX_IMPORTANT })
              : t('notifications.settings.important.add')}
          </option>
          {left.map((p) => (
            <option key={p.id} value={p.id}>
              {p.name}
            </option>
          ))}
        </select>
        {chosen.length === 0 ? (
          <p className="notif-grid-desc">{t('notifications.settings.important.none')}</p>
        ) : (
          <ul className="notif-chips" aria-label={t('notifications.settings.important.title')}>
            {chosen.map((id) => {
              const name = nameOf(id) || t('notifications.someone');
              return (
                <li key={id}>
                  <bdi>{name}</bdi>
                  <button
                    type="button"
                    aria-label={t('notifications.settings.important.remove', { name })}
                    onClick={() => update(chosen.filter((c) => c !== id))}
                  >
                    <X size={13} aria-hidden="true" />
                  </button>
                </li>
              );
            })}
          </ul>
        )}
      </CardContent>
    </Card>
  );
}
