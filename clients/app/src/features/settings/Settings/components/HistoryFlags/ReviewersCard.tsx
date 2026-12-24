import React, { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Input } from '../../../../../shared/components/ui';
import { useReviewers, useSetReviewers } from '../../../../../shared/hooks/queries/useHistoryFlags';
import { DIM, SettingCard, TOUCH, type SettingProps } from './SettingCard';

const MAX_REVIEWERS = 20;
/** Below this many people the list is short enough to read without a search. */
const SEARCH_FROM = 8;

const same = (a: string[], b: string[]): boolean =>
  a.length === b.length && a.every((id) => b.includes(id));

export const ReviewersCard: React.FC<SettingProps> = ({ businessId, canManage }) => {
  const { t } = useTranslation();
  const query = useReviewers(businessId);
  const save = useSetReviewers(businessId);
  const [draft, setDraft] = useState<string[] | null>(null);
  const [search, setSearch] = useState('');

  const saved = query.data?.chosen ?? [];
  const chosen = draft ?? saved;
  const full = chosen.length >= MAX_REVIEWERS;

  return (
    <SettingCard
      title={t('settings.historyFlags.reviewers.title')}
      description={t('settings.historyFlags.reviewers.description')}
      canManage={canManage}
      query={query}
      save={save}
      changed={draft !== null && !same(draft, saved)}
      onSubmit={() => save.mutate(chosen, { onSuccess: () => setDraft(null) })}
      onDiscard={() => {
        save.reset();
        setDraft(null);
      }}
    >
      {({ options }) => {
        const wanted = search.trim().toLocaleLowerCase();
        const shown = options.filter((person) => person.name.toLocaleLowerCase().includes(wanted));
        return (
          <>
            <p className="text-sm" aria-live="polite">
              {chosen.length === 0
                ? t('settings.historyFlags.reviewers.default')
                : t('settings.historyFlags.reviewers.chosen', {
                    number: chosen.length,
                    max: MAX_REVIEWERS,
                  })}
            </p>
            {options.length >= SEARCH_FROM ? (
              <Input
                type="search"
                className={TOUCH}
                value={search}
                aria-label={t('settings.historyFlags.reviewers.search')}
                placeholder={t('settings.historyFlags.reviewers.search')}
                onChange={(event) => setSearch(event.target.value)}
              />
            ) : null}
            {shown.length === 0 ? (
              <p className="text-sm" style={DIM}>
                {t('settings.historyFlags.reviewers.nobody')}
              </p>
            ) : (
              <ul className="max-h-80 divide-y divide-[var(--dash-border)] overflow-y-auto">
                {shown.map(({ userId, name }) => {
                  const on = chosen.includes(userId);
                  return (
                    <li key={userId}>
                      <label className="flex min-h-11 cursor-pointer items-center gap-3 py-2">
                        <input
                          type="checkbox"
                          className="h-5 w-5 shrink-0 accent-[var(--dash-text)]"
                          checked={on}
                          disabled={!canManage || save.isPending || (full && !on)}
                          onChange={() => {
                            save.reset();
                            setDraft(
                              on ? chosen.filter((id) => id !== userId) : [...chosen, userId]
                            );
                          }}
                        />
                        <bdi className="min-w-0 break-words text-sm">{name}</bdi>
                      </label>
                    </li>
                  );
                })}
              </ul>
            )}
          </>
        );
      }}
    </SettingCard>
  );
};
