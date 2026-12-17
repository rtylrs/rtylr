import React from 'react';
import { StickyNote } from 'lucide-react';
import { useTranslation } from 'react-i18next';

interface OrderNotesProps {
  note?: string;
  deliveryAddress?: string;
  items?: readonly { id?: string; name?: string; notes?: string }[];
  className?: string;
}

const OrderNotes: React.FC<OrderNotesProps> = ({ note, deliveryAddress, items = [], className = '' }) => {
  const { t } = useTranslation();
  const lines = items
    .filter((item) => item.notes?.trim())
    .map((item) => t('orders.notes.item', { item: item.name, note: item.notes?.trim() }));
  if (note) lines.push(t('orders.notes.order', { note }));
  if (deliveryAddress) lines.push(t('orders.notes.address', { address: deliveryAddress }));
  if (lines.length === 0) return null;

  return (
    <div
      role="note"
      className={`flex items-start gap-2 rounded-lg border border-amber-500/40 bg-amber-500/10 px-3 py-2 text-sm text-pos-text ${className}`}
    >
      <StickyNote className="mt-0.5 h-4 w-4 shrink-0 text-amber-500" aria-hidden="true" />
      <div className="min-w-0 space-y-0.5">
        {lines.map((line, index) => (
          <p key={index} className="whitespace-pre-line break-words">
            {line}
          </p>
        ))}
      </div>
    </div>
  );
};

export default OrderNotes;
