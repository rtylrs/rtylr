import React from 'react';
import { useTranslation } from 'react-i18next';
import { formatCurrency, formatExactCurrency } from '../../shared/utils/format';
import { useDrawerCash } from './useDrawerCash';

interface DrawerCashTilesProps {
  floatLabel: string;
  expectedLabel: string;
}

/** The opening float and expected cash, saying so when they are only this device's count. */
const DrawerCashTiles: React.FC<DrawerCashTilesProps> = ({ floatLabel, expectedLabel }) => {
  const { t } = useTranslation();
  const cash = useDrawerCash();
  if (!cash) return null;
  const { source, currency } = cash;
  const money = (value: number) => (currency ? formatExactCurrency(value, currency) : formatCurrency(value));
  const tiles = [
    { label: floatLabel, value: cash.openingFloat },
    { label: source === 'device' ? t('drawerCash.thisDevice') : expectedLabel, value: cash.expectedCash },
  ];
  const notes = [
    ...(source === 'device' ? [t('drawerCash.thisDeviceNote')] : []),
    ...(source === 'server' && cash.waiting ? [t('drawerCash.waiting')] : []),
  ];

  return (
    <div className="space-y-2" aria-busy={source === 'reading'}>
      <div className="grid grid-cols-2 gap-3">
        {tiles.map(({ label, value }) => (
          <div key={label} className="min-w-0 p-4 rounded-xl bg-pos-card border border-pos-border">
            <div className="text-xs text-pos-muted uppercase">{label}</div>
            <div className="text-xl md:text-2xl font-bold text-pos-text break-words">
              {source === 'reading' ? (
                <span aria-label={t('drawerCash.reading')}>…</span>
              ) : (
                <span dir="ltr">{money(value)}</span>
              )}
            </div>
          </div>
        ))}
      </div>
      {notes.map((note) => (
        <p key={note} role="note" className="text-xs text-pos-muted">
          {note}
        </p>
      ))}
    </div>
  );
};

export default DrawerCashTiles;
