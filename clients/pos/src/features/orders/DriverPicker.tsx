import React, { useCallback, useEffect, useId, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { SetOrderDriverResponse } from '@voxire/voxie/pos/orders/v1/types';
import ConfirmModal from '../../shared/components/ConfirmModal';
import SearchBar from '../../shared/components/SearchBar';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import type { StaffMember } from '@voxire/utils/pos-history';
import { fetchLocationStaff } from '../history/historyApi';

const SEARCH_FROM = 9;

interface DriverPickerProps {
  /** The order as staff call it, such as #4. */
  order: string;
  locationId: number;
  /** The driver now on the order, or an empty id. */
  current: { userId: string; name: string };
  /** Saves the driver; an empty id clears it. */
  save: (userId: string) => Promise<SetOrderDriverResponse>;
  onSaved: (saved: SetOrderDriverResponse) => void;
  /** `stale` after any failed save: the order may no longer be as shown. */
  onClose: (stale: boolean) => void;
}

function statusOf(error: unknown): number | null {
  if (!error || typeof error !== 'object' || !('statusCode' in error)) return null;
  return typeof error.statusCode === 'number' ? error.statusCode : null;
}

const DriverPicker: React.FC<DriverPickerProps> = ({
  order,
  locationId,
  current,
  save,
  onSaved,
  onClose,
}) => {
  const { t } = useTranslation();
  const id = useId();
  const online = useOfflineQueueStore((s) => s.online);
  const [staff, setStaff] = useState<StaffMember[] | null>(null);
  const [loadError, setLoadError] = useState<{ text: string; retry: boolean } | null>(null);
  const [picked, setPicked] = useState(current.userId);
  const [search, setSearch] = useState('');
  const [saving, setSaving] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [stale, setStale] = useState(false);
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    if (!online) return;
    let cancelled = false;
    setLoadError(null);
    const token = useEmployeeSessionStore.getState().employee?.operatorToken;
    fetchLocationStaff(locationId, token)
      .then((members) => {
        if (!cancelled) setStaff(members);
      })
      .catch((error: unknown) => {
        if (cancelled) return;
        switch (statusOf(error)) {
          case 401:
            setLoadError({ text: t('orders.driver.staffSignedOut'), retry: false });
            break;
          case 403:
            setLoadError({ text: t('orders.driver.staffDenied'), retry: false });
            break;
          default:
            setLoadError({ text: t('orders.driver.staffFailed'), retry: true });
        }
      });
    return () => {
      cancelled = true;
    };
  }, [locationId, online, attempt, t]);

  const saveFailure = useCallback(
    (error: unknown): string => {
      const status = statusOf(error);
      // The answer may have been lost after the server saved the driver.
      if (status === null || status >= 500) return t('orders.driver.unconfirmed');
      switch (status) {
        case 409:
          return t('orders.driver.orderClosed');
        case 404:
          return t('orders.driver.notHere');
        case 401:
          return t('orders.driver.signedOut');
        case 403:
          return t('orders.driver.denied');
        default:
          return t('orders.driver.saveFailed');
      }
    },
    [t]
  );

  const submit = async () => {
    setSaving(true);
    setSaveError(null);
    try {
      onSaved(await save(picked));
    } catch (error) {
      setStale(true);
      setSaveError(saveFailure(error));
    } finally {
      setSaving(false);
    }
  };

  const wanted = search.trim().toLocaleLowerCase();
  const options = [
    ...(current.userId ? [{ userId: '', name: t('orders.driver.none') }] : []),
    ...(staff ?? []).filter((member) => member.name.toLocaleLowerCase().includes(wanted)),
  ];

  return (
    <ConfirmModal
      open
      title={t('orders.driver.title', { order })}
      message={
        current.userId
          ? t('orders.driver.now', { name: current.name || current.userId })
          : t('orders.driver.hint')
      }
      confirmText={saving ? t('orders.driver.saving') : t('common.save')}
      pending={saving}
      confirmDisabled={!online || staff === null || picked === current.userId}
      onConfirm={() => void submit()}
      onCancel={() => onClose(stale)}
    >
      {!online && (
        <p role="alert" className="text-sm font-medium text-amber-300">
          {t('orders.driver.offline')}
        </p>
      )}
      {saveError && (
        <p role="alert" className="text-sm font-medium text-red-400">
          {saveError}
        </p>
      )}
      {staff === null && loadError ? (
        <div className="space-y-2">
          <p role="alert" className="text-sm font-medium text-red-400">
            {loadError.text}
          </p>
          {loadError.retry && (
            <button
              type="button"
              onClick={() => setAttempt((n) => n + 1)}
              disabled={!online}
              className="h-11 rounded-lg bg-white/10 px-4 text-sm font-semibold text-pos-text hover:bg-white/20 disabled:opacity-50"
            >
              {t('orders.driver.retry')}
            </button>
          )}
        </div>
      ) : staff === null ? (
        online && (
          <p role="status" className="text-sm text-pos-muted">
            {t('orders.driver.loading')}
          </p>
        )
      ) : (
        <>
          {staff.length === 0 && (
            <p className="text-sm text-pos-muted">{t('orders.driver.noStaff')}</p>
          )}
          {staff.length >= SEARCH_FROM && (
            <SearchBar
              value={search}
              onChange={setSearch}
              placeholder={t('orders.driver.search')}
              enableVoice={false}
            />
          )}
          {wanted && !options.some((option) => option.userId) && (
            <p className="text-sm text-pos-muted">{t('orders.driver.noMatch')}</p>
          )}
          <fieldset disabled={saving}>
            <legend className="sr-only">{t('orders.driver.title', { order })}</legend>
            <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
              {options.map((option) => (
                <label
                  key={option.userId || 'none'}
                  className={`flex min-h-12 cursor-pointer items-center gap-3 rounded-lg px-4 py-2 text-base font-medium ${
                    picked === option.userId ? 'bg-pos-text text-pos-bg' : 'bg-white/8 text-pos-text'
                  }`}
                >
                  <input
                    type="radio"
                    name={`${id}-driver`}
                    value={option.userId}
                    checked={picked === option.userId}
                    onChange={() => setPicked(option.userId)}
                    className="size-5 shrink-0"
                  />
                  <span dir="auto" className="min-w-0 break-words">
                    {option.name}
                  </span>
                </label>
              ))}
            </div>
          </fieldset>
        </>
      )}
    </ConfirmModal>
  );
};

export default DriverPicker;
