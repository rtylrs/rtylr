import React from 'react';
import { CheckCircle, Clock as ClockIcon, FileText, Send, ThumbsUp, Trash2 } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import type { TFunction } from 'i18next';
import {
  displayPurchaseOrderStatus,
  type PurchaseOrderDisplayStatus,
} from './purchaseOrderStatusUtils';

export const purchaseOrderStatusStyle: Record<
  PurchaseOrderDisplayStatus,
  {
    color: string;
    bg: string;
    icon: React.ComponentType<{ size?: number; style?: React.CSSProperties }>;
  }
> = {
  Draft: { color: 'var(--hub-text-muted)', bg: 'var(--hub-hover)', icon: FileText },
  Partial: {
    color: 'var(--erp-purple)',
    bg: 'color-mix(in srgb, var(--erp-purple) 12%, transparent)',
    icon: ClockIcon,
  },
  Approved: {
    color: 'var(--erp-info)',
    bg: 'color-mix(in srgb, var(--erp-info) 12%, transparent)',
    icon: ThumbsUp,
  },
  Sent: {
    color: 'var(--erp-accent)',
    bg: 'color-mix(in srgb, var(--erp-accent) 10%, transparent)',
    icon: Send,
  },
  Received: {
    color: 'var(--erp-success)',
    bg: 'color-mix(in srgb, var(--erp-success) 10%, transparent)',
    icon: CheckCircle,
  },
  Cancelled: {
    color: 'var(--erp-danger)',
    bg: 'color-mix(in srgb, var(--erp-danger) 12%, transparent)',
    icon: Trash2,
  },
};

export function purchaseOrderStatusLabel(t: TFunction, status: PurchaseOrderDisplayStatus): string {
  return t(`erp.purchasing.status.${status.toLowerCase()}`);
}

const PurchaseOrderStatusBadge: React.FC<{ status: string | undefined }> = ({ status }) => {
  const { t } = useTranslation();
  const display = displayPurchaseOrderStatus(status ?? '');
  const style = purchaseOrderStatusStyle[display];
  return (
    <span
      className="text-[10px] font-medium px-2 py-0.5 rounded-full whitespace-nowrap"
      style={{ background: style.bg, color: style.color }}
    >
      {purchaseOrderStatusLabel(t, display)}
    </span>
  );
};

export default PurchaseOrderStatusBadge;
