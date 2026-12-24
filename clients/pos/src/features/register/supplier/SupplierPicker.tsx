import React, { useId, useState } from 'react';
import { Plus, Truck } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import {
  matchSuppliers,
  supplierNamed,
  supplierWithPhone,
  useRegisterSupplierStore,
} from '../../../shared/stores/registerSupplierStore';
import type { EntrySupplier } from '../../cash-drop/cashDrawerWorkflow';

interface SupplierPickerProps {
  value: EntrySupplier | null;
  onChange: (supplier: EntrySupplier | null) => void;
  disabled?: boolean;
}

/** The server keeps at most this many characters of a supplier's name. */
const MAX_NAME_LENGTH = 255;
/** Enough to pick from on a phone; typing more narrows the list. */
const MAX_SHOWN = 8;

const inputClass =
  'w-full h-12 px-3 rounded-lg bg-white/8 border border-pos-border text-pos-text text-base outline-none focus:border-pos-text';

/**
 * Picks one of the business's suppliers from the list the till keeps, so it
 * works offline, or takes a new name that the server adds when the entry
 * arrives.
 */
const SupplierPicker: React.FC<SupplierPickerProps> = ({ value, onChange, disabled }) => {
  const { t } = useTranslation();
  const suppliers = useRegisterSupplierStore((s) => s.suppliers);
  const [query, setQuery] = useState('');
  const inputId = useId();
  const hintId = useId();

  const pick = (supplier: EntrySupplier | null) => {
    setQuery('');
    onChange(supplier);
  };

  if (value) {
    return (
      <div className="space-y-1.5">
        <div className="text-xs text-pos-muted uppercase">{t('register.supplier.label')}</div>
        <div className="flex items-center gap-3 rounded-lg border border-pos-border bg-white/5 p-3">
          <Truck className="h-5 w-5 shrink-0 text-pos-muted" aria-hidden="true" />
          <div className="min-w-0 flex-1">
            <p className="truncate text-base font-semibold text-pos-text" dir="auto">
              {value.name}
            </p>
            {!value.id && <p className="text-xs text-pos-muted">{t('register.supplier.new')}</p>}
          </div>
          <button
            type="button"
            disabled={disabled}
            onClick={() => pick(null)}
            className="h-11 shrink-0 rounded-lg bg-white/8 px-3 text-sm font-semibold text-pos-text disabled:opacity-50"
          >
            {t('register.supplier.change')}
          </button>
        </div>
      </div>
    );
  }

  const typed = query.trim().replace(/\s+/g, ' ');
  // The supplier with exactly the typed name or phone comes first, so the cap on
  // shown matches can never hide it while Add is withheld for it.
  const exact = typed ? (supplierNamed(suppliers, typed) ?? supplierWithPhone(suppliers, typed)) : null;
  const found = typed ? matchSuppliers(suppliers, typed) : [];
  const matches = (exact ? [exact, ...found.filter((s) => s.id !== exact.id)] : found).slice(0, MAX_SHOWN);
  const canAdd = typed !== '' && exact === null;

  return (
    <div className="space-y-1.5">
      <label htmlFor={inputId} className="block text-xs text-pos-muted uppercase">
        {t('register.supplier.label')}
      </label>
      <input
        id={inputId}
        type="search"
        dir="auto"
        autoComplete="off"
        value={query}
        maxLength={MAX_NAME_LENGTH}
        disabled={disabled}
        aria-describedby={hintId}
        onChange={(e) => setQuery(e.target.value)}
        className={inputClass}
      />
      <p id={hintId} className="text-xs text-pos-muted">
        {t('register.supplier.hint')}
      </p>
      {(matches.length > 0 || canAdd) && (
        <ul className="space-y-1.5">
          {matches.map((supplier) => (
            <li key={supplier.id}>
              <button
                type="button"
                disabled={disabled}
                onClick={() => pick({ id: supplier.id, name: supplier.name })}
                className="flex min-h-11 w-full items-center justify-between gap-3 rounded-lg border border-pos-border bg-pos-card px-3 py-2 text-start text-pos-text hover:border-white/25 disabled:opacity-50"
              >
                <span className="min-w-0 truncate font-semibold" dir="auto">
                  {supplier.name}
                </span>
                {supplier.phone && (
                  <span className="shrink-0 text-xs text-pos-muted" dir="ltr">
                    {supplier.phone}
                  </span>
                )}
              </button>
            </li>
          ))}
          {canAdd && (
            <li>
              <button
                type="button"
                disabled={disabled}
                onClick={() => pick({ id: null, name: typed })}
                className="flex min-h-11 w-full items-center gap-2 rounded-lg border border-dashed border-pos-border px-3 py-2 text-start text-pos-text hover:border-white/25 disabled:opacity-50"
              >
                <Plus className="h-4 w-4 shrink-0" aria-hidden="true" />
                <span className="min-w-0 truncate">{t('register.supplier.add', { name: typed })}</span>
              </button>
            </li>
          )}
        </ul>
      )}
    </div>
  );
};

export default SupplierPicker;
