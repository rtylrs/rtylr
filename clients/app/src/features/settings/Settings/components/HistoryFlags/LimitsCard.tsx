import React, { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Input } from '../../../../../shared/components/ui';
import {
  useFlagLimits,
  useSetFlagLimits,
  type FlagLimits,
} from '../../../../../shared/hooks/queries/useHistoryFlags';
import { resolveMinorUnits } from '../../../../../shared/lib/minorUnits';
import { DIM, SettingCard, TOUCH, type SettingProps } from './SettingCard';

interface Draft {
  voids: string;
  short: string;
  edits: boolean;
}

const MAX_VOIDS = 1000;

const draftOf = (limits: FlagLimits): Draft => ({
  voids: limits.voidsPerShift?.toString() ?? '',
  short: limits.shortClose ?? '',
  edits: limits.editsAfterClose,
});

const validVoids = (text: string): boolean => /^\d*$/.test(text) && Number(text) <= MAX_VOIDS;

/** Whether an amount is empty or fits the currency's decimals. */
function validAmount(text: string, currency: string): boolean {
  const [, decimals = ''] = text.split('.');
  return (
    text === '' ||
    (/^\d{1,12}(\.\d+)?$/.test(text) && decimals.length <= resolveMinorUnits(currency))
  );
}

export const LimitsCard: React.FC<SettingProps> = ({ businessId, canManage }) => {
  const { t } = useTranslation();
  const query = useFlagLimits(businessId);
  const save = useSetFlagLimits(businessId);
  const [draft, setDraft] = useState<Draft | null>(null);
  const [checked, setChecked] = useState(false);

  const saved = query.data;
  const shown = draft ?? (saved ? draftOf(saved) : null);
  const changed =
    saved !== undefined &&
    draft !== null &&
    JSON.stringify(draft) !== JSON.stringify(draftOf(saved));
  const badVoids = checked && shown !== null && !validVoids(shown.voids);
  const badShort =
    checked && shown !== null && saved !== undefined && !validAmount(shown.short, saved.currency);

  const edit = (change: Partial<Draft>): void => {
    if (!shown) return;
    save.reset();
    setDraft({ ...shown, ...change });
  };

  const submit = (): void => {
    if (!draft || !saved) return;
    setChecked(true);
    if (!validVoids(draft.voids) || !validAmount(draft.short, saved.currency)) return;
    save.mutate(
      {
        voidsPerShift: draft.voids === '' ? null : Number(draft.voids),
        shortClose: draft.short || null,
        currency: saved.currency,
        editsAfterClose: draft.edits,
      },
      {
        onSuccess: () => {
          setDraft(null);
          setChecked(false);
        },
      }
    );
  };

  const amount = (
    field: 'voids' | 'short',
    label: string,
    hint: string,
    error: string | null
  ): React.ReactNode => {
    const id = `flag-limit-${field}`;
    return (
      <div className="space-y-1">
        <label htmlFor={id} className="block text-sm font-medium">
          {label}
        </label>
        <Input
          id={id}
          dir="ltr"
          inputMode={field === 'voids' ? 'numeric' : 'decimal'}
          autoComplete="off"
          className={`${TOUCH} max-w-48`}
          value={shown?.[field] ?? ''}
          placeholder={t('settings.historyFlags.limits.never')}
          disabled={!canManage || save.isPending}
          aria-invalid={error !== null}
          aria-describedby={`${id}-hint${error ? ` ${id}-error` : ''}`}
          onChange={(event) => edit({ [field]: event.target.value.trim() })}
        />
        <p id={`${id}-hint`} className="text-xs" style={DIM}>
          {hint}
        </p>
        {error ? (
          <p id={`${id}-error`} role="alert" className="text-sm text-destructive">
            {error}
          </p>
        ) : null}
      </div>
    );
  };

  return (
    <SettingCard
      title={t('settings.historyFlags.limits.title')}
      description={t('settings.historyFlags.limits.description')}
      canManage={canManage}
      query={query}
      save={save}
      changed={changed}
      onSubmit={submit}
      onDiscard={() => {
        save.reset();
        setDraft(null);
        setChecked(false);
      }}
    >
      {({ currency }) => (
        <>
          {amount(
            'voids',
            t('settings.historyFlags.limits.voids'),
            t('settings.historyFlags.limits.voidsHint'),
            badVoids ? t('settings.historyFlags.limits.voidsInvalid', { max: MAX_VOIDS }) : null
          )}
          {amount(
            'short',
            t('settings.historyFlags.limits.short', { currency }),
            t('settings.historyFlags.limits.shortHint', { currency }),
            badShort ? t('settings.historyFlags.limits.shortInvalid', { currency }) : null
          )}
          <label htmlFor="flag-limit-edits" className="flex min-h-11 cursor-pointer gap-3 py-1">
            <input
              id="flag-limit-edits"
              type="checkbox"
              role="switch"
              className="mt-0.5 h-5 w-5 shrink-0 accent-[var(--dash-text)]"
              checked={shown?.edits ?? false}
              disabled={!canManage || save.isPending}
              aria-labelledby="flag-limit-edits-name"
              aria-describedby="flag-limit-edits-hint"
              onChange={(event) => edit({ edits: event.target.checked })}
            />
            <span className="min-w-0">
              <span id="flag-limit-edits-name" className="block text-sm font-medium">
                {t('settings.historyFlags.limits.edits')}
              </span>
              <span id="flag-limit-edits-hint" className="block text-xs" style={DIM}>
                {t('settings.historyFlags.limits.editsHint')}
              </span>
            </span>
          </label>
        </>
      )}
    </SettingCard>
  );
};
