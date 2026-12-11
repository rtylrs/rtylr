import React from 'react';
import { useTranslation } from 'react-i18next';
import type { StockLevel } from './useInventory';

interface StockLocationBreakdownProps {
  levels?: StockLevel[];
  isError?: boolean;
}

/** Lists where a product's stock is held, so stock outside every warehouse stays visible. */
const StockLocationBreakdown: React.FC<StockLocationBreakdownProps> = ({ levels, isError }) => {
  const { t } = useTranslation();

  if (isError) {
    return (
      <p className="mt-0.5 text-[11px]" role="status" style={{ color: 'var(--erp-danger)' }}>
        {t('erp.inventory.levelsFailed')}
      </p>
    );
  }
  if (!levels || levels.length === 0) return null;

  const label = (level: StockLevel): string => {
    if (level.locationKind === 'unassigned') return t('erp.inventory.notAssigned');
    if (level.locationKind === 'pos_branch') return t('erp.inventory.posBranch');
    return level.locationName ?? '';
  };

  return (
    <ul className="mt-0.5 space-y-0.5 text-[11px]" aria-label={t('erp.inventory.byLocation')}>
      {levels.map((level, index) => (
        <li
          key={`${level.locationKind}:${level.warehouseId ?? ''}:${level.locationName ?? ''}:${index}`}
          className="flex gap-1"
          style={{
            color:
              level.locationKind === 'unassigned' ? 'var(--erp-warning)' : 'var(--hub-text-muted)',
          }}
        >
          <span className="min-w-0 break-words">{label(level)}</span>
          <span className="shrink-0 font-medium">{level.onHand ?? 0}</span>
        </li>
      ))}
    </ul>
  );
};

export default StockLocationBreakdown;
