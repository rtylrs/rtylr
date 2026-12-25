import { createOneKitClient } from '@voxire/api';
import { UserServiceClient } from '@voxire/voxie/pos/user/v1/client';
import React, { useCallback, useEffect, useState } from 'react';
import { toast } from 'sonner';
import { useTranslation } from 'react-i18next';
import { Loader2, ShieldCheck, UserX, KeyRound } from 'lucide-react';
import ScreenLayout from '../../layouts/ScreenLayout';
import ManagerRequired from '../../shared/components/ManagerRequired';
import { useCapabilities } from '../../shared/hooks/useCapabilities';
import { useTerminalContextStore } from '../../shared/stores/terminalContextStore';
import { digitsOnly } from '../../shared/utils/digits';
import { errorText } from '../../shared/utils/translatableError';
import { PIN_MAX_LENGTH, PIN_MIN_LENGTH } from '../login/pinPolicy';
import {
  mapPOSUsers,
  buildStaffUpdate,
  type StaffUser,
  type StaffEdits,
  type StaffRole,
} from './staffWorkflow';

const userClient = createOneKitClient(UserServiceClient, 'pos');

const ROLE_OPTIONS: StaffRole[] = ['manager', 'cashier', 'server', 'bartender', 'kitchen'];

const CAP_FIELDS: { key: keyof StaffEdits; labelKey: string }[] = [
  { key: 'canVoid', labelKey: 'staff.capabilities.canVoid' },
  { key: 'canRefund', labelKey: 'staff.capabilities.canRefund' },
  { key: 'canApplyDiscount', labelKey: 'staff.capabilities.canApplyDiscount' },
  { key: 'canOpenDrawer', labelKey: 'staff.capabilities.canOpenDrawer' },
];

/** Display labels only: the role id itself is what the API stores. */
const ROLE_LABEL_KEYS: Record<StaffRole, string> = {
  manager: 'staff.roles.manager',
  cashier: 'staff.roles.cashier',
  server: 'staff.roles.server',
  bartender: 'staff.roles.bartender',
  kitchen: 'staff.roles.kitchen',
};

const PIN_RANGE = { min: PIN_MIN_LENGTH, max: PIN_MAX_LENGTH };

const editsFromUser = (u: StaffUser): StaffEdits => ({
  role: u.role,
  isActive: u.isActive,
  maxDiscountPct: u.maxDiscountPct,
  canVoid: u.canVoid,
  canRefund: u.canRefund,
  canOpenDrawer: u.canOpenDrawer,
  canApplyDiscount: u.canApplyDiscount,
  newPin: '',
});

const StaffScreen: React.FC = () => {
  const { t } = useTranslation();
  const { locationId } = useTerminalContextStore();
  const { role } = useCapabilities();
  const isManager = role === 'manager';

  const [users, setUsers] = useState<StaffUser[]>([]);
  const [loading, setLoading] = useState(true);
  const [selected, setSelected] = useState<StaffUser | null>(null);
  const [edits, setEdits] = useState<StaffEdits | null>(null);
  const [saving, setSaving] = useState(false);

  const load = useCallback(async () => {
    if (!locationId) return;
    setLoading(true);
    try {
      const data = await userClient.listPOSUsers({ locationId: String(locationId) });
      setUsers(mapPOSUsers(data.users ?? []));
    } catch {
      toast.error(t('staff.loadFailed'));
    } finally {
      setLoading(false);
    }
  }, [locationId, t]);

  useEffect(() => {
    if (isManager) void load();
    else setLoading(false);
  }, [isManager, load]);

  const openEditor = (u: StaffUser): void => {
    setSelected(u);
    setEdits(editsFromUser(u));
  };

  const closeEditor = (): void => {
    setSelected(null);
    setEdits(null);
  };

  const save = async (): Promise<void> => {
    if (!selected || !edits) return;
    setSaving(true);
    try {
      await userClient.updatePOSUser(buildStaffUpdate(selected, edits));
      toast.success(edits.newPin ? t('staff.savedPinReset') : t('staff.updated'));
      closeEditor();
      await load();
    } catch (error) {
      toast.error(
        errorText(error, (key) => t(key, PIN_RANGE), 'staff.errors.saveFailed')
      );
    } finally {
      setSaving(false);
    }
  };

  const deactivate = async (u: StaffUser): Promise<void> => {
    try {
      await userClient.deactivatePOSUser({ id: String(u.id) });
      toast.success(t('staff.deactivated', { name: u.name }));
      closeEditor();
      await load();
    } catch {
      toast.error(t('staff.errors.deactivateFailed'));
    }
  };

  if (!isManager) {
    return (
      <ScreenLayout title={t('staff.title')}>
        <ManagerRequired action={t('staff.managerAction')} />
      </ScreenLayout>
    );
  }

  return (
    <ScreenLayout title={t('staff.title')} subtitle={t('staff.subtitle')}>
      <div className="p-5 max-w-2xl">
        {loading ? (
          <div className="flex justify-center py-12">
            <Loader2 className="w-7 h-7 animate-spin text-pos-muted" />
          </div>
        ) : users.length === 0 ? (
          <p className="text-sm text-pos-muted py-8 text-center">
            {t('staff.empty')}
          </p>
        ) : (
          <div className="grid gap-2">
            {users.map((u) => (
              <button
                key={u.id}
                onClick={() => openEditor(u)}
                className="flex items-center justify-between p-4 rounded-xl bg-pos-card border border-pos-border hover:border-blue-500/50 transition-colors text-start"
              >
                <div className="flex items-center gap-3">
                  <div className="w-10 h-10 rounded-full bg-blue-500/10 flex items-center justify-center font-bold text-blue-400">
                    {u.name.charAt(0).toUpperCase()}
                  </div>
                  <div>
                    <p className="text-sm font-semibold text-pos-text flex items-center gap-1.5">
                      {u.name}
                      {u.role === 'manager' && <ShieldCheck className="w-3.5 h-3.5 text-emerald-500" />}
                      {!u.isActive && <span className="text-[10px] text-pos-muted">{t('staff.inactive')}</span>}
                    </p>
                    <p className="text-[11px] text-pos-muted">{t(ROLE_LABEL_KEYS[u.role])}</p>
                  </div>
                </div>
              </button>
            ))}
          </div>
        )}
      </div>

      {/* Editor */}
      {selected && edits && (
        <div
          className="fixed inset-0 z-50 flex items-end sm:items-center justify-center bg-black/50 p-4"
          onClick={closeEditor}
        >
          <div
            className="w-full max-w-md bg-pos-card border border-pos-border rounded-2xl p-5 space-y-4"
            onClick={(e) => e.stopPropagation()}
          >
            <div>
              <h2 className="text-base font-bold text-pos-text">{selected.name}</h2>
              <p className="text-[11px] text-pos-muted">{t('staff.editorSubtitle')}</p>
            </div>

            <div className="space-y-1.5">
              <label className="text-xs text-pos-muted">{t('staff.role')}</label>
              <select
                value={edits.role}
                onChange={(e) => setEdits({ ...edits, role: e.target.value as StaffRole })}
                className="w-full h-11 px-3 rounded-lg bg-pos-bg border border-pos-border text-pos-text text-sm outline-none"
              >
                {ROLE_OPTIONS.map((r) => (
                  <option key={r} value={r}>
                    {t(ROLE_LABEL_KEYS[r])}
                  </option>
                ))}
              </select>
            </div>

            <div className="grid grid-cols-2 gap-2">
              {CAP_FIELDS.map((c) => {
                const on = Boolean(edits[c.key]);
                return (
                  <button
                    key={c.key}
                    onClick={() => setEdits({ ...edits, [c.key]: !on })}
                    className="flex items-center justify-between px-3 py-2.5 rounded-lg text-start text-xs"
                    style={{
                      background: on ? 'rgba(16,185,129,0.08)' : 'var(--pos-input, rgba(255,255,255,0.04))',
                      border: `1px solid ${on ? 'rgba(16,185,129,0.4)' : 'transparent'}`,
                    }}
                  >
                    <span className={on ? 'text-emerald-400 font-medium' : 'text-pos-muted'}>
                      {t(c.labelKey)}
                    </span>
                    <span className={on ? 'text-emerald-400' : 'text-pos-muted'}>{on ? t('staff.on') : t('staff.off')}</span>
                  </button>
                );
              })}
            </div>

            <div className="space-y-1.5">
              <label htmlFor="staff-max-discount" className="text-xs text-pos-muted">
                {t('staff.maxDiscount')}
              </label>
              <input
                id="staff-max-discount"
                type="number"
                inputMode="decimal"
                value={edits.maxDiscountPct}
                onChange={(e) => setEdits({ ...edits, maxDiscountPct: Number(e.target.value) || 0 })}
                aria-describedby="staff-max-discount-hint"
                className="w-full h-11 px-3 rounded-lg bg-pos-bg border border-pos-border text-pos-text text-sm outline-none"
              />
              <p id="staff-max-discount-hint" className="text-[11px] text-pos-muted">
                {t('staff.maxDiscountHint')}
              </p>
              {edits.canApplyDiscount && !(edits.maxDiscountPct > 0) && (
                <p
                  role="alert"
                  className="rounded-lg border border-amber-500/40 bg-amber-500/10 px-3 py-2 text-xs text-amber-300"
                >
                  {t('staff.zeroLimitWarning')}
                </p>
              )}
            </div>

            <div className="space-y-1.5">
              <label className="text-xs text-pos-muted flex items-center gap-1.5">
                <KeyRound className="w-3.5 h-3.5" /> {t('staff.resetPin')}
              </label>
              <input
                type="password"
                inputMode="numeric"
                // A saved password manager can fill a long secret past maxLength,
                // so the field is marked as a new credential as well.
                autoComplete="new-password"
                maxLength={PIN_MAX_LENGTH}
                value={edits.newPin ?? ''}
                onChange={(e) =>
                  setEdits({ ...edits, newPin: digitsOnly(e.target.value, PIN_MAX_LENGTH) })
                }
                placeholder={t('staff.resetPinPlaceholder')}
                className="w-full h-11 px-3 rounded-lg bg-pos-bg border border-pos-border text-pos-text text-sm outline-none"
              />
              <p className="text-[11px] text-pos-muted">
                {t('staff.pinHint', PIN_RANGE)}
              </p>
            </div>

            <div className="flex items-center justify-between gap-2 pt-1">
              <button
                onClick={() => void deactivate(selected)}
                className="inline-flex items-center gap-1.5 h-10 px-3 rounded-lg text-xs font-medium text-destructive hover:bg-destructive/10"
              >
                <UserX className="w-4 h-4" /> {t('staff.deactivate')}
              </button>
              <div className="flex items-center gap-2">
                <button
                  onClick={closeEditor}
                  className="h-10 px-4 rounded-lg text-sm text-pos-muted hover:text-pos-text"
                >
                  {t('common.cancel')}
                </button>
                <button
                  onClick={() => void save()}
                  disabled={saving}
                  className="h-10 px-5 rounded-lg text-sm font-semibold bg-pos-text text-pos-bg disabled:opacity-50"
                >
                  {saving ? t('pos.order.saving') : t('common.save')}
                </button>
              </div>
            </div>
          </div>
        </div>
      )}
    </ScreenLayout>
  );
};

export default StaffScreen;
