import React from 'react';
import { Trans, useTranslation } from 'react-i18next';
import { useNavigate } from 'react-router-dom';
import { ChevronRight, ShieldCheck, ShieldAlert } from 'lucide-react';
import ScreenLayout from '../../layouts/ScreenLayout';
import { useCapabilities } from '../../shared/hooks/useCapabilities';

// Each action is gated by a capability flag. There is no separate manager PIN
// in the unified identity model: the signed-in operator either holds the
// capability or a manager signs in via the roster. The destination screens
// self-gate too (defence in depth), so this menu is purely navigational.
type ActionId = 'void' | 'refund' | 'discount' | 'reopen';
const ACTIONS: { id: ActionId; route: string; cap: keyof ReturnType<typeof useCapabilities> }[] = [
  { id: 'void', route: '/orders?reopen=1', cap: 'canVoid' },
  // Paid orders, each with its Refund button, live under Past.
  { id: 'refund', route: '/orders?view=past', cap: 'canRefund' },
  { id: 'discount', route: '/orders', cap: 'canApplyDiscount' },
  { id: 'reopen', route: '/orders?reopen=1', cap: 'canVoid' },
];

const OverrideScreen: React.FC = () => {
  const navigate = useNavigate();
  const caps = useCapabilities();
  const { t } = useTranslation();
  const labels: Record<ActionId, string> = {
    void: t('override.actions.void'),
    refund: t('override.actions.refund'),
    discount: t('override.actions.discount'),
    reopen: t('override.actions.reopen'),
  };

  return (
    <ScreenLayout title={t('override.title')}>
      <div className="p-5 max-w-xl space-y-3">
        <p className="text-sm text-pos-muted">
          <Trans
            i18nKey="override.intro"
            t={t}
            values={{ role: caps.role || t('override.thisOperator') }}
            components={{ role: <span className="text-pos-text font-medium capitalize" /> }}
          />
        </p>
        <div className="grid grid-cols-1 gap-2">
          {ACTIONS.map((a) => {
            const allowed = Boolean(caps[a.cap]);
            return (
              <button
                key={a.id}
                disabled={!allowed}
                onClick={() => allowed && navigate(a.route)}
                className={`flex items-center justify-between h-14 px-4 rounded-xl text-sm font-semibold transition-colors ${
                  allowed
                    ? 'bg-white/8 text-pos-text hover:bg-white/14'
                    : 'bg-white/4 text-pos-muted cursor-not-allowed'
                }`}
              >
                <span className="flex items-center gap-2">
                  {allowed ? (
                    <ShieldCheck className="w-4 h-4 text-emerald-500" />
                  ) : (
                    <ShieldAlert className="w-4 h-4 text-amber-500" />
                  )}
                  {labels[a.id]}
                </span>
                {allowed && <ChevronRight className="pos-directional-icon w-4 h-4" aria-hidden="true" />}
              </button>
            );
          })}
        </div>
      </div>
    </ScreenLayout>
  );
};

export default OverrideScreen;
