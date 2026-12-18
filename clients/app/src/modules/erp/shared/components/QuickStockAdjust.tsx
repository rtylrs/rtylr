import React, { useState } from 'react';
import { Minus, Plus } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useAdjustInventory } from '../../features/inventory/useInventory';
import { useWarehouses } from '../../features/warehouses/useWarehouses';
import { toast } from 'sonner';

interface QuickStockAdjustProps {
  productId: string;
  currentStock: number;
  onChange?: (newStock: number) => void;
}

const QuickStockAdjust: React.FC<QuickStockAdjustProps> = ({
  productId,
  currentStock,
  onChange,
}) => {
  const { t } = useTranslation();
  const [stock, setStock] = useState(currentStock);
  const [warehouseId, setWarehouseId] = useState('');
  const adjust = useAdjustInventory();
  const { data: warehouses = [] } = useWarehouses();
  // With one warehouse (or none) the server picks the location; with several
  // the person must say which warehouse the change applies to.
  const needsWarehouse = warehouses.length > 1;
  const disabled = adjust.isPending || (needsWarehouse && !warehouseId);

  const bump = (delta: number) => {
    const prev = stock;
    const next = Math.max(0, stock + delta);
    setStock(next);
    adjust.mutate(
      {
        productId,
        change: delta,
        type: 'adjustment',
        notes: 'Quick stock adjustment',
        ...(needsWarehouse ? { warehouseId } : {}),
      },
      {
        onSuccess: () => {
          toast.success(
            t('erp.inventory.quickAdjusted', { change: delta > 0 ? `+${delta}` : String(delta) })
          );
          onChange?.(next);
        },
        onError: () => {
          // Roll back the optimistic update so the UI matches the backend.
          setStock(prev);
        },
      }
    );
  };

  const buttonStyle = { color: 'var(--hub-text-muted)', opacity: disabled ? 0.4 : 1 };

  return (
    <div className="flex flex-wrap items-center gap-2">
      {needsWarehouse && (
        <select
          value={warehouseId}
          onChange={(event) => setWarehouseId(event.target.value)}
          aria-label={t('erp.inventory.adjustWarehouse')}
          className="h-11 w-full min-w-0 max-w-full rounded-lg px-2 text-base outline-none"
          style={{
            background: 'var(--hub-input-bg)',
            border: '1px solid var(--hub-border)',
            color: 'var(--hub-text)',
          }}
        >
          <option value="">{t('erp.inventory.chooseWarehouse')}</option>
          {warehouses.map((warehouse) => (
            <option key={warehouse.id} value={warehouse.id}>
              {warehouse.name}
            </option>
          ))}
        </select>
      )}
      <div
        className="inline-flex items-center gap-1 rounded-lg p-0.5"
        style={{ background: 'var(--hub-hover)' }}
      >
        <button
          type="button"
          onClick={() => bump(-1)}
          disabled={disabled || stock <= 0}
          aria-label={t('erp.inventory.decreaseStock')}
          className="h-11 w-11 rounded flex items-center justify-center"
          style={{ ...buttonStyle, opacity: disabled || stock <= 0 ? 0.4 : 1 }}
        >
          <Minus size={16} />
        </button>
        <span
          className="text-xs font-semibold min-w-[32px] text-center"
          style={{ color: 'var(--hub-text)' }}
        >
          {stock}
        </span>
        <button
          type="button"
          onClick={() => bump(1)}
          disabled={disabled}
          aria-label={t('erp.inventory.increaseStock')}
          className="h-11 w-11 rounded flex items-center justify-center"
          style={buttonStyle}
        >
          <Plus size={16} />
        </button>
      </div>
    </div>
  );
};

export default QuickStockAdjust;
