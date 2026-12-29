import React, { useId } from 'react';
import { useTranslation } from 'react-i18next';
import { HISTORY_GROUPS } from '@voxire/utils/pos-history';
import { Button, Input, Label, Select } from '../../../shared/components/ui';
import type { FilterProblem, HistoryKind, TillHistoryFilters as Filters } from './filters';

interface TillHistoryFiltersProps {
  filters: Filters;
  onChange: (patch: Partial<Filters>) => void;
  onClear: (() => void) | null;
  problem: FilterProblem | null;
  locations: { id: string; name: string }[];
  /** The registers of the chosen location, or of all that are offered. */
  registers: { id: string; name: string }[];
  /** Whether the person reads every location, or only those granted to them. */
  everyLocation: boolean;
  /** The currencies the business accepts. Without them there is no amount filter. */
  currencies: string[];
  disabled: boolean;
}

const KINDS: readonly HistoryKind[] = [...HISTORY_GROUPS, 'flagged'];

export const TillHistoryFilters: React.FC<TillHistoryFiltersProps> = ({
  filters,
  onChange,
  onClear,
  problem,
  locations,
  registers,
  everyLocation,
  currencies,
  disabled,
}) => {
  const { t } = useTranslation();
  const id = useId();
  const field = (name: string): { id: string } => ({ id: `${id}-${name}` });
  const wrong = problem ? { 'aria-invalid': true, 'aria-describedby': `${id}-problem` } : {};
  const amountWrong = problem && problem !== 'days' ? wrong : {};
  return (
    <fieldset disabled={disabled} className="min-w-0 space-y-3">
      <legend className="sr-only">{t('posHistory.filters')}</legend>
      <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        <div className="min-w-0">
          <Label htmlFor={field('from').id}>{t('posHistory.fromDay')}</Label>
          <Input
            {...field('from')}
            {...(problem === 'days' ? wrong : {})}
            type="date"
            value={filters.fromDay}
            onChange={(e) => e.target.value && onChange({ fromDay: e.target.value })}
          />
        </div>
        <div className="min-w-0">
          <Label htmlFor={field('to').id}>{t('posHistory.toDay')}</Label>
          <Input
            {...field('to')}
            {...(problem === 'days' ? wrong : {})}
            type="date"
            value={filters.toDay}
            onChange={(e) => e.target.value && onChange({ toDay: e.target.value })}
          />
        </div>
        <div className="col-span-2 min-w-0 sm:col-span-1">
          <Label htmlFor={field('location').id}>{t('posHistory.location')}</Label>
          <Select
            {...field('location')}
            value={filters.locationId}
            onChange={(e) => onChange({ locationId: e.target.value, registerId: '' })}
          >
            <option value="">
              {t(everyLocation ? 'posHistory.allLocations' : 'posHistory.allYourLocations')}
            </option>
            {locations.map((location) => (
              <option key={location.id} value={location.id}>
                {location.name}
              </option>
            ))}
          </Select>
        </div>
        {registers.length > 0 && (
          <div className="col-span-2 min-w-0 sm:col-span-1">
            <Label htmlFor={field('register').id}>{t('posHistory.register')}</Label>
            <Select
              {...field('register')}
              value={filters.registerId}
              onChange={(e) => onChange({ registerId: e.target.value })}
            >
              <option value="">{t('posHistory.allRegisters')}</option>
              {registers.map((register) => (
                <option key={register.id} value={register.id}>
                  {register.name}
                </option>
              ))}
            </Select>
          </div>
        )}
        <div className="col-span-2 min-w-0 sm:col-span-1">
          <Label htmlFor={field('kind').id}>{t('posHistory.kind')}</Label>
          <Select
            {...field('kind')}
            value={filters.kind}
            onChange={(e) =>
              onChange({ kind: KINDS.find((kind) => kind === e.target.value) ?? '' })
            }
          >
            <option value="">{t('posHistory.allKinds')}</option>
            {KINDS.map((kind) => (
              <option key={kind} value={kind}>
                {t(kind === 'flagged' ? 'posHistory.flaggedKind' : `posHistory.groups.${kind}`)}
              </option>
            ))}
          </Select>
        </div>
        <div className="col-span-2 min-w-0 sm:col-span-1">
          <Label htmlFor={field('person').id}>{t('posHistory.personSearch')}</Label>
          <Input
            {...field('person')}
            type="search"
            dir="auto"
            maxLength={100}
            placeholder={t('posHistory.personHint')}
            value={filters.person}
            onChange={(e) => onChange({ person: e.target.value })}
          />
        </div>
        {currencies.length > 0 && (
          <>
            <div className="min-w-0">
              <Label htmlFor={field('min').id}>{t('posHistory.minAmount')}</Label>
              <Input
                {...field('min')}
                {...amountWrong}
                inputMode="decimal"
                dir="ltr"
                value={filters.minAmount}
                onChange={(e) => onChange({ minAmount: e.target.value })}
              />
            </div>
            <div className="min-w-0">
              <Label htmlFor={field('max').id}>{t('posHistory.maxAmount')}</Label>
              <Input
                {...field('max')}
                {...amountWrong}
                inputMode="decimal"
                dir="ltr"
                value={filters.maxAmount}
                onChange={(e) => onChange({ maxAmount: e.target.value })}
              />
            </div>
            <div className="col-span-2 min-w-0 sm:col-span-1">
              <Label htmlFor={field('currency').id}>{t('posHistory.currency')}</Label>
              <Select
                {...field('currency')}
                value={filters.currency}
                onChange={(e) => onChange({ currency: e.target.value })}
              >
                {currencies.map((code) => (
                  <option key={code} value={code}>
                    {code}
                  </option>
                ))}
              </Select>
            </div>
          </>
        )}
      </div>
      {(filters.minAmount || filters.maxAmount) && !problem && (
        <p className="text-xs text-[var(--dash-text-dim)]">{t('posHistory.amountHint')}</p>
      )}
      {problem && (
        <p id={`${id}-problem`} role="alert" className="text-sm text-[var(--dash-text)]">
          {t(`posHistory.problems.${problem}`)}
        </p>
      )}
      {onClear && (
        <Button variant="ghost" size="sm" onClick={onClear}>
          {t('posHistory.clear')}
        </Button>
      )}
    </fieldset>
  );
};
