import React, { useState, useEffect, useCallback } from 'react';
import { createOneKitClient } from '@voxire/api';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import { Loader2, ChevronLeft, ShieldCheck, MapPin, UserPlus } from 'lucide-react';
import { AccessServiceClient } from '@voxire/voxie/pos/access/v1/client';
import { UserServiceClient } from '@voxire/voxie/pos/user/v1/client';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useTerminalContextStore } from '../../shared/stores/terminalContextStore';
import { useUserStore } from '../../shared/stores/userStore';
import { RtylrWordmark } from '../../shared/components/RtylrWordmark';
import { normalizeDigits } from '../../shared/utils/digits';
import { errorText } from '../../shared/utils/translatableError';
import { PIN_MAX_LENGTH, PIN_MIN_LENGTH, isNewPin, isVerifiablePin, pinSlots } from './pinPolicy';
import type { RosterMember } from './rosterWorkflow';

const accessClient = createOneKitClient(AccessServiceClient, 'pos');
const userClient = createOneKitClient(UserServiceClient, 'pos');

function httpStatus(err: unknown): number | undefined {
  if (!err || typeof err !== 'object') return undefined;
  const value = err as { status?: unknown; statusCode?: unknown; response?: { status?: unknown } };
  const status = value.statusCode ?? value.status ?? value.response?.status;
  return typeof status === 'number' ? status : undefined;
}

const KEYS = [
  ['1', '2', '3'],
  ['4', '5', '6'],
  ['7', '8', '9'],
  ['', '0', '⌫'],
];

type Step = 'roster' | 'enter' | 'setup';

const PinLogin: React.FC = () => {
  const { t } = useTranslation();
  const locationId = useTerminalContextStore((s) => s.locationId);
  const terminalId = useTerminalContextStore((s) => s.terminalId);
  const clearTerminalContext = useTerminalContextStore((s) => s.clearTerminalContext);
  const effectiveAccess = useUserStore((s) => s.effectiveAccess);
  const userId = useUserStore((s) => s.userId);
  const authenticatePin = useEmployeeSessionStore((s) => s.authenticatePin);
  const loading = useEmployeeSessionStore((s) => s.loading);
  const error = useEmployeeSessionStore((s) => s.error);
  const errorKey = useEmployeeSessionStore((s) => s.errorKey);
  const clearError = useEmployeeSessionStore((s) => s.clearError);

  const [roster, setRoster] = useState<RosterMember[]>([]);
  const [rosterLoading, setRosterLoading] = useState(true);
  const [rosterError, setRosterError] = useState(false);
  const [assigningSelf, setAssigningSelf] = useState(false);
  const [step, setStep] = useState<Step>('roster');
  const [member, setMember] = useState<RosterMember | null>(null);
  const [pin, setPin] = useState('');
  const [confirmPin, setConfirmPin] = useState('');
  const [settingPin, setSettingPin] = useState(false);
  const [confirmReset, setConfirmReset] = useState(false);
  const [resettingPin, setResettingPin] = useState(false);
  const [revealPin, setRevealPin] = useState(false);
  const [shake, setShake] = useState(false);
  const submittingRef = React.useRef(false);
  const mountedRef = React.useRef(true);

  const busy = loading || settingPin || resettingPin;
  const numericUserId = Number(userId);
  const hasPosEmployeeManage = Boolean(
    effectiveAccess?.apps?.some(
      (app) =>
        app.appId === 'pos' &&
        app.hasAccess &&
        app.permissions?.includes('pos:employees:manage')
    )
  );
  const isLocationManager =
    Number.isFinite(numericUserId) &&
    numericUserId > 0 &&
    roster.some((entry) => entry.userId === numericUserId && entry.isManager);
  const canResetPin = Boolean(
    effectiveAccess?.isOwner ||
      effectiveAccess?.isAdmin ||
      hasPosEmployeeManage ||
      isLocationManager
  );
  const canSelfAssign =
    Boolean(effectiveAccess?.isOwner || effectiveAccess?.isAdmin) &&
    Number.isFinite(numericUserId) &&
    numericUserId > 0 &&
    !roster.some((entry) => entry.userId === numericUserId);

  const loadRoster = useCallback(async () => {
    if (!locationId) return;
    setRosterLoading(true);
    setRosterError(false);
    try {
      const data = await accessClient.getLocationRoster({ locationId: String(locationId) });
      setRoster(
        (data.roster ?? []).flatMap((entry) => {
          const entryUserId = Number(entry.userId);
          const name = entry.name ?? '';
          if (!Number.isFinite(entryUserId) || entryUserId <= 0 || !name.trim()) return [];
          return [
            {
              userId: entryUserId,
              name,
              hasPin: entry.hasPin ?? false,
              isManager: entry.isManager ?? false,
              posRole: entry.posRole ?? '',
            },
          ];
        })
      );
    } catch (err) {
      const status = httpStatus(err);
      // Stale location from another workspace or revoked location access: return
      // to LocationSelect so the operator can pick a valid location.
      if (status === 404 || status === 403) {
        clearTerminalContext?.();
        return;
      }
      setRosterError(true);
    } finally {
      setRosterLoading(false);
    }
  }, [clearTerminalContext, locationId]);

  const handleAssignSelf = useCallback(async () => {
    if (!locationId || !Number.isFinite(numericUserId) || numericUserId <= 0 || assigningSelf) {
      return;
    }
    setAssigningSelf(true);
    try {
      await accessClient.assignLocation({
        userId: String(numericUserId),
        locationId: String(locationId),
        canManagePosUsers: true,
        canManageTerminals: true,
        canViewReports: true,
      });
      await loadRoster();
    } catch (err) {
      const msg = err instanceof Error ? err.message : t('login.roster.assignSelfError');
      toast.error(msg);
    } finally {
      if (mountedRef.current) setAssigningSelf(false);
    }
  }, [assigningSelf, loadRoster, locationId, numericUserId, t]);

  useEffect(() => {
    void loadRoster();
  }, [loadRoster]);

  useEffect(() => {
    return () => {
      mountedRef.current = false;
    };
  }, []);

  const flashShake = useCallback(() => {
    if (!mountedRef.current) return;
    setShake(true);
    window.setTimeout(() => {
      if (mountedRef.current) setShake(false);
    }, 500);
  }, []);

  const resetToRoster = (): void => {
    if (busy) return;
    setStep('roster');
    setMember(null);
    setPin('');
    setConfirmPin('');
    setConfirmReset(false);
    clearError();
  };

  const pickMember = (m: RosterMember): void => {
    clearError();
    setMember(m);
    setPin('');
    setConfirmPin('');
    setConfirmReset(false);
    setStep(m.hasPin ? 'enter' : 'setup');
  };

  const handleResetPin = useCallback(async () => {
    if (!member || !locationId || !canResetPin || resettingPin) return;
    setResettingPin(true);
    try {
      await userClient.resetPIN({
        userId: String(member.userId),
        locationId: String(locationId),
        terminalId: terminalId ? String(terminalId) : undefined,
      });
      toast.success(t('login.pin.resetSuccess', { name: member.name }));
      if (mountedRef.current) {
        setConfirmReset(false);
        setStep('roster');
        setMember(null);
        setPin('');
        setConfirmPin('');
        clearError();
      }
      await loadRoster();
    } catch (err) {
      if (httpStatus(err) === 404) {
        clearTerminalContext?.();
        return;
      }
      const msg = err instanceof Error ? err.message : t('login.pin.resetError');
      toast.error(msg);
    } finally {
      if (mountedRef.current) setResettingPin(false);
    }
  }, [canResetPin, clearError, clearTerminalContext, loadRoster, locationId, member, resettingPin, t, terminalId]);

  const submitEnter = useCallback(
    async (value: string) => {
      if (!member || !locationId) return;
      if (submittingRef.current) return;
      submittingRef.current = true;
      try {
        await authenticatePin(locationId, member.userId, value);
        // success → AppShell sees isActive and renders the POS
      } catch {
        flashShake();
        if (mountedRef.current) setPin('');
      } finally {
        submittingRef.current = false;
      }
    },
    [authenticatePin, flashShake, locationId, member]
  );

  const submitSetup = useCallback(async () => {
    if (!member || !locationId) return;
    if (submittingRef.current) return;
    if (pin !== confirmPin) {
      flashShake();
      setConfirmPin('');
      toast.error(t('login.pin.mismatch'));
      return;
    }
    submittingRef.current = true;
    setSettingPin(true);
    try {
      await userClient.setPIN({
        userId: String(member.userId),
        locationId: String(locationId),
        name: member.name,
        pin,
      });
      // Immediately sign in with the PIN just set.
      await authenticatePin(locationId, member.userId, pin);
    } catch (err) {
      toast.error(errorText(err, t, 'login.pin.setError'));
      if (mountedRef.current) {
        setPin('');
        setConfirmPin('');
        setStep('setup');
      }
    } finally {
      submittingRef.current = false;
      if (mountedRef.current) setSettingPin(false);
    }
  }, [authenticatePin, confirmPin, flashShake, locationId, member, pin, t]);

  // A PIN is 4-12 digits now, so no single "field is full" length exists to
  // submit on: submitting at 4 would truncate a 6-12 digit PIN and submitting at
  // 6 would lock out a legacy 4-digit one. Both steps confirm explicitly.
  const isSetup = step === 'setup';
  const canSubmit = isSetup ? isNewPin(pin) && isNewPin(confirmPin) : isVerifiablePin(pin);

  const confirmSubmit = useCallback(() => {
    if (busy || submittingRef.current || !canSubmit) return;
    if (isSetup) void submitSetup();
    else void submitEnter(pin);
  }, [busy, canSubmit, isSetup, pin, submitEnter, submitSetup]);

  // The active field for the keypad: PIN first, then confirm during setup.
  const activeValue = isSetup && isNewPin(pin) ? confirmPin : pin;

  useEffect(() => {
    if (step !== 'setup' || activeValue.length === 0) {
      setRevealPin(false);
      return;
    }
    setRevealPin(true);
    const timeout = window.setTimeout(() => setRevealPin(false), 900);
    return () => window.clearTimeout(timeout);
  }, [activeValue, step]);

  // The keypad writes to the confirm field once the first field is a whole PIN.
  const setActive = (updater: (prev: string) => string): void => {
    if (isSetup && isNewPin(pin)) setConfirmPin(updater);
    else setPin(updater);
  };

  const pushDigit = useCallback(
    (d: string) => {
      if (busy) return;
      clearError();
      setActive((p) => (p.length < PIN_MAX_LENGTH ? p + d : p));
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [busy, clearError, step, pin]
  );

  const deleteDigit = useCallback(() => {
    if (busy) return;
    clearError();
    setActive((p) => p.slice(0, -1));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [busy, clearError, step, pin]);

  useEffect(() => {
    if (step === 'roster' || busy) return;
    const onKey = (e: KeyboardEvent): void => {
      if (confirmReset) {
        if (e.key === 'Escape') setConfirmReset(false);
        return;
      }
      // An Arabic-locale keyboard reports ٤ rather than 4; comparing the raw
      // key against '0'-'9' would drop the keystroke and the PIN never fills.
      const digit = normalizeDigits(e.key);
      if (digit.length === 1 && digit >= '0' && digit <= '9') pushDigit(digit);
      if (e.key === 'Backspace') deleteDigit();
      if (e.key === 'Enter') confirmSubmit();
      if (e.key === 'Escape') resetToRoster();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [step, busy, confirmReset, pushDigit, deleteDigit, confirmSubmit]);

  const handleKey = (key: string): void => {
    if (busy) return;
    if (key === '⌫') deleteDigit();
    else if (key !== '') pushDigit(key);
  };

  // ── Roster step ────────────────────────────────────────────────
  if (step === 'roster') {
    return (
      <div className="min-h-screen flex items-center justify-center bg-pos-bg p-6">
        <div className="w-full max-w-md">
          <div className="flex flex-col items-center gap-1 text-center mb-8">
            <RtylrWordmark className="text-2xl" />
            <h1 className="text-lg font-bold text-pos-text mt-2">{t('login.roster.title')}</h1>
            <p className="text-xs text-pos-muted">{t('login.roster.subtitle')}</p>
          </div>

          {rosterLoading ? (
            <div className="flex justify-center py-12">
              <Loader2 className="w-7 h-7 animate-spin text-pos-muted" />
            </div>
          ) : rosterError ? (
            <div className="text-center py-10">
              <p className="text-sm text-destructive mb-3">{t('login.roster.loadError')}</p>
              <button
                onClick={() => void loadRoster()}
                className="text-xs text-pos-muted hover:text-pos-text underline"
              >
                {t('login.roster.retry')}
              </button>
            </div>
          ) : roster.length === 0 ? (
            <div className="text-center py-10 space-y-4">
              <div>
                <p className="text-sm text-pos-muted">{t('login.roster.empty')}</p>
                <p className="text-xs text-pos-muted mt-1">
                  {t('login.roster.emptyHint')}
                </p>
              </div>
              {canSelfAssign && (
                <button
                  type="button"
                  onClick={() => void handleAssignSelf()}
                  disabled={assigningSelf}
                  className="inline-flex items-center gap-2 rounded-xl bg-blue-500 px-4 py-2.5 text-xs font-semibold text-white hover:bg-blue-600 transition-colors disabled:opacity-50"
                >
                  {assigningSelf ? (
                    <Loader2 className="w-3.5 h-3.5 animate-spin" />
                  ) : (
                    <UserPlus className="w-3.5 h-3.5" />
                  )}
                  {t('login.roster.addSelf')}
                </button>
              )}
            </div>
          ) : (
            <div className="space-y-4">
              <div
                className={
                  roster.length === 1 ? 'flex justify-center' : 'grid grid-cols-2 gap-3'
                }
              >
                {roster.map((m) => (
                  <button
                    key={m.userId}
                    onClick={() => pickMember(m)}
                    className={`flex w-full flex-col items-center gap-2 rounded-2xl border border-pos-border bg-pos-card p-5 transition-colors hover:border-blue-500/50 ${
                      roster.length === 1 ? 'max-w-72' : ''
                    }`}
                  >
                    <div className="w-14 h-14 rounded-full bg-blue-500/10 flex items-center justify-center text-lg font-bold text-blue-400">
                      {m.name.charAt(0).toUpperCase()}
                    </div>
                    <span className="text-sm font-semibold text-pos-text text-center leading-tight">
                      {m.name}
                    </span>
                    <span className="text-[10px] text-pos-muted capitalize flex items-center gap-1">
                      {m.isManager && <ShieldCheck className="w-3 h-3 text-emerald-500" />}
                      {m.hasPin ? m.posRole || t('login.roster.defaultRole') : t('login.roster.setUpPin')}
                    </span>
                  </button>
                ))}
              </div>
              {canSelfAssign && (
                <div className="flex justify-center">
                  <button
                    type="button"
                    onClick={() => void handleAssignSelf()}
                    disabled={assigningSelf}
                    className="inline-flex items-center gap-1.5 text-xs text-pos-muted hover:text-pos-text transition-colors disabled:opacity-50"
                  >
                    {assigningSelf ? (
                      <Loader2 className="w-3.5 h-3.5 animate-spin" />
                    ) : (
                      <UserPlus className="w-3.5 h-3.5" />
                    )}
                    {t('login.roster.addSelf')}
                  </button>
                </div>
              )}
            </div>
          )}

          {!rosterLoading && clearTerminalContext && (
            <div className="mt-6 flex justify-center">
              <button
                type="button"
                onClick={() => clearTerminalContext()}
                className="inline-flex items-center gap-1.5 text-xs text-pos-muted hover:text-pos-text transition-colors"
              >
                <MapPin className="w-3.5 h-3.5" />
                {t('login.roster.switchLocation')}
              </button>
            </div>
          )}
        </div>
      </div>
    );
  }

  // ── PIN entry / setup step ─────────────────────────────────────
  const confirming = isSetup && isNewPin(pin);
  const title = isSetup
    ? confirming
      ? t('login.pin.confirmTitle')
      : t('login.pin.createTitle')
    : t('login.pin.greeting', { name: member?.name?.split(' ')[0] ?? '' });
  const subtitle = isSetup
    ? confirming
      ? t('login.pin.confirmSubtitle')
      : t('login.pin.createSubtitle', { min: PIN_MIN_LENGTH, max: PIN_MAX_LENGTH })
    : t('login.pin.enterSubtitle');
  const busyTitle = resettingPin
    ? t('login.pin.busy.resettingTitle')
    : settingPin
      ? t('login.pin.busy.settingTitle')
      : t('login.pin.busy.verifyingTitle');
  const busySubtitle = resettingPin
    ? t('login.pin.busy.resettingSubtitle')
    : settingPin
      ? t('login.pin.busy.settingSubtitle')
      : t('login.pin.busy.verifyingSubtitle');
  const displayTitle = busy ? busyTitle : title;
  const displaySubtitle = busy ? busySubtitle : subtitle;

  return (
    <div className="min-h-screen flex items-center justify-center bg-pos-bg">
      <div className="w-full max-w-sm bg-pos-card border border-pos-border rounded-2xl p-8 flex flex-col items-center gap-6">
        <button
          onClick={resetToRoster}
          disabled={busy}
          className="self-start flex items-center gap-1 text-xs text-pos-muted hover:text-pos-text transition-colors disabled:opacity-40 disabled:cursor-not-allowed"
        >
          <ChevronLeft className="pos-directional-icon w-3.5 h-3.5" aria-hidden="true" /> {t('login.pin.back')}
        </button>

        <div className="flex flex-col items-center gap-1 text-center">
          <h1 className="text-lg font-bold text-pos-text">{displayTitle}</h1>
          <p className="text-xs text-pos-muted">{displaySubtitle}</p>
        </div>

        {busy ? (
          <div
            role="status"
            aria-live="polite"
            className="flex h-64 w-full flex-col items-center justify-center gap-4"
          >
            <Loader2 className="h-9 w-9 animate-spin text-pos-muted" />
            <span className="sr-only">{busyTitle}</span>
          </div>
        ) : (
          <>
            <div
              className={`flex w-full justify-center gap-2 ${shake ? 'animate-[shake_0.5s_ease-in-out]' : ''}`}
            >
              {Array.from({ length: pinSlots(activeValue.length) }).map((_, i) => (
                <span
                  key={i}
                  className={`flex-1 max-w-12 h-12 rounded-xl border flex items-center justify-center text-lg font-bold tabular-nums transition-colors ${
                    error
                      ? 'border-destructive bg-destructive/15 text-destructive'
                      : i < activeValue.length
                        ? 'border-pos-text/70 bg-white/8 text-pos-text'
                        : 'border-pos-border bg-transparent text-pos-muted'
                  }`}
                >
                  {i < activeValue.length ? (isSetup && revealPin ? activeValue[i] : '•') : ''}
                </span>
              ))}
            </div>

            {error && <p className="text-xs text-destructive text-center">{errorKey ? t(errorKey) : error}</p>}

            <div className="flex flex-col gap-2 w-full">
              {KEYS.map((row, ri) => (
                <div key={ri} className="flex gap-2 justify-center">
                  {row.map((key, ki) => (
                    <button
                      key={ki}
                      className={`w-16 h-14 rounded-xl text-base font-semibold transition-colors ${
                        key === ''
                          ? 'invisible'
                          : key === '⌫'
                            ? 'bg-transparent text-pos-muted hover:bg-white/8'
                            : 'bg-white/8 text-pos-text hover:bg-white/14 active:scale-95'
                      }`}
                      onClick={() => handleKey(key)}
                      disabled={key === ''}
                      aria-label={key === '⌫' ? t('login.pin.delete') : key}
                    >
                      {key}
                    </button>
                  ))}
                </div>
              ))}
            </div>

            <button
              onClick={confirmSubmit}
              disabled={!canSubmit}
              className="w-full h-11 rounded-xl text-sm font-semibold bg-pos-text text-pos-bg disabled:opacity-40"
            >
              {isSetup ? t('login.pin.setPin') : t('login.pin.signIn')}
            </button>

            {!isSetup && canResetPin && member && (
              <div className="w-full pt-1 border-t border-pos-border flex flex-col items-center gap-2">
                {confirmReset ? (
                  <>
                    <p className="text-xs text-pos-muted text-center">
                      {t('login.pin.resetConfirm', { name: member.name })}
                    </p>
                    <div className="flex w-full gap-2">
                      <button
                        type="button"
                        onClick={() => setConfirmReset(false)}
                        className="flex-1 h-9 rounded-xl border border-pos-border text-xs font-medium text-pos-muted hover:text-pos-text transition-colors"
                      >
                        {t('login.pin.cancel')}
                      </button>
                      <button
                        type="button"
                        onClick={() => void handleResetPin()}
                        className="flex-1 h-9 rounded-xl bg-destructive text-xs font-semibold text-white hover:opacity-90 transition-opacity"
                      >
                        {t('login.pin.confirmReset')}
                      </button>
                    </div>
                  </>
                ) : (
                  <button
                    type="button"
                    onClick={() => setConfirmReset(true)}
                    className="text-xs text-pos-muted hover:text-pos-text underline transition-colors"
                  >
                    {t('login.pin.resetPin')}
                  </button>
                )}
              </div>
            )}
          </>
        )}
      </div>
    </div>
  );
};

export default PinLogin;
