import { create } from 'zustand';
import { persist } from 'zustand/middleware';
import {
  createOneKitClient,
  readTokenFromCookie,
  readTokenUserId,
  resolveTenantBusinessId,
} from '@voxire/api';
import { UserServiceClient } from '@voxire/voxie/pos/user/v1/client';
import {
  getActiveLocationScope,
  posBusinessStorage,
  withPersistenceSuppressed,
} from '../services/storage/posTenantStorage';
import { queueSignOut } from '../services/auth/signOutQueue';
import { TranslatableError } from '../utils/translatableError';
import { useTerminalContextStore } from './terminalContextStore';

const userClient = createOneKitClient(UserServiceClient, 'pos');

export interface EmployeeCapabilities {
  canVoid: boolean;
  canRefund: boolean;
  canOpenDrawer: boolean;
  canApplyDiscount: boolean;
  maxDiscountPct: number;
}

export interface Employee {
  /** The team user behind the PIN. */
  id: string;
  posUserId: string;
  locationId: number;
  name: string;
  role: string;
  capabilities: EmployeeCapabilities;
  /** Signed at PIN sign-in and required for active sessions. Older stored rows may lack it. */
  operatorToken?: string | null;
  /** When operatorToken stops being accepted for new entries (ISO 8601). */
  operatorTokenExpiresAt?: string | null;
}

interface EmployeeSessionState {
  employee: Employee | null;
  isActive: boolean;
  loading: boolean;
  error: string | null;
  /** The translation to show for error, when it has one. */
  errorKey: string | null;
}

interface EmployeeSessionActions {
  authenticatePin: (locationId: number, userId: number, pin: string) => Promise<void>;
  /** Names the till's new register in the current sign-in, so its History lines do too. */
  moveToRegister: (locationId: number, terminalId: number) => Promise<void>;
  endSession: () => void;
  clearError: () => void;
}

const INVALID_EMPLOYEE_ERROR = 'Employee login returned invalid employee data';
const BLANK_PIN_ERROR = 'Enter your employee PIN';
const DEVICE_NO_ACCESS_ERROR = "This device's account has no access to this location";
const NOT_ASSIGNED_ERROR = 'Not assigned to this location';
const NOT_ASSIGNED_CODE = 'POS_NOT_ASSIGNED_TO_LOCATION';

function sessionUnavailable(): TranslatableError {
  return new TranslatableError(INVALID_EMPLOYEE_ERROR, 'login.pin.sessionUnavailable');
}

function hasStatus(error: unknown, status: number): boolean {
  return (
    error !== null &&
    typeof error === 'object' &&
    'statusCode' in error &&
    error.statusCode === status
  );
}

export function isForbidden(error: unknown): boolean {
  return hasStatus(error, 403);
}

/** The register this till runs as at a location, for the History to name. */
function registerAt(locationId: number): string | undefined {
  const till = useTerminalContextStore.getState();
  return till.terminalId && till.locationId === locationId ? String(till.terminalId) : undefined;
}

export function isNotAssigned(error: unknown): boolean {
  return (
    isForbidden(error) &&
    error !== null &&
    typeof error === 'object' &&
    'code' in error &&
    error.code === NOT_ASSIGNED_CODE
  );
}

function positiveId(value: unknown): string | null {
  if (typeof value !== 'number' && typeof value !== 'string') return null;
  const numeric = Number(value);
  return Number.isSafeInteger(numeric) && numeric > 0 ? String(numeric) : null;
}

function trimmedText(value: unknown): string | null {
  if (typeof value !== 'string') return null;
  const trimmed = value.trim();
  return trimmed || null;
}

function asBool(value: unknown): boolean {
  return value === true;
}

function asNumber(value: unknown): number {
  const n = Number(value);
  return Number.isFinite(n) ? n : 0;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return !!value && typeof value === 'object' && !Array.isArray(value);
}

// Stored employees nest the capability flags. A fresh PIN response has them at the top level.
function readEmployee(raw: unknown, source: 'pin' | 'storage'): Employee | null {
  if (!isRecord(raw)) return null;
  const stored = source === 'storage';
  const id = positiveId(stored ? raw.id : (raw.userId ?? raw.user_id));
  const posUserId = positiveId(raw.posUserId ?? raw.pos_user_id);
  const locationId = positiveId(raw.locationId ?? raw.location_id);
  const name = trimmedText(raw.displayName ?? raw.display_name ?? raw.name);
  const flags = stored ? raw.capabilities : raw;
  if (!id || !posUserId || !locationId || !name || !isRecord(flags)) return null;

  const employee = {
    id,
    posUserId,
    locationId: Number(locationId),
    name,
    role: trimmedText(raw.role) ?? 'cashier',
    capabilities: {
      canVoid: asBool(flags.canVoid ?? flags.can_void),
      canRefund: asBool(flags.canRefund ?? flags.can_refund),
      canOpenDrawer: asBool(flags.canOpenDrawer ?? flags.can_open_drawer),
      canApplyDiscount: asBool(flags.canApplyDiscount ?? flags.can_apply_discount),
      maxDiscountPct: asNumber(flags.maxDiscountPct ?? flags.max_discount_pct),
    },
    operatorToken: trimmedText(raw.operatorToken ?? raw.operator_token),
    operatorTokenExpiresAt: trimmedText(
      raw.operatorTokenExpiresAt ?? raw.operator_token_expires_at
    ),
  };
  const location = getActiveLocationScope();
  if (employee.locationId !== location) return null;
  return pinSignInRemainingMs(employee, Date.now()) === 0 ? null : employee;
}

/** Null means signed out. Incomplete sessions need a fresh PIN immediately. */
export function pinSignInRemainingMs(employee: Employee | null, now: number): number | null {
  if (!employee) return null;
  const expiresAt = trimmedText(employee.operatorTokenExpiresAt);
  if (!trimmedText(employee.operatorToken) || !expiresAt) return 0;
  if (!/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d+)?(?:Z|[+-]\d{2}:\d{2})$/.test(expiresAt)) {
    return 0;
  }
  const at = Date.parse(expiresAt);
  if (!Number.isFinite(at)) return 0;
  // Date.parse normalizes dates such as February 30 into the following month.
  const date = expiresAt.slice(0, 10);
  if (new Date(date).toISOString().slice(0, 10) !== date) return 0;
  return Math.max(0, at - now);
}

export const useEmployeeSessionStore = create<EmployeeSessionState & EmployeeSessionActions>()(
  persist(
    (set, get) => ({
      employee: null,
      isActive: false,
      loading: false,
      error: null,
      errorKey: null,

      authenticatePin: async (locationId: number, userId: number, pin: string) => {
        const normalizedPin = pin.trim();
        if (!normalizedPin) {
          set({ loading: false, error: BLANK_PIN_ERROR, errorKey: null });
          throw new Error(BLANK_PIN_ERROR);
        }

        const businessId = resolveTenantBusinessId();
        const deviceUser = readTokenUserId(readTokenFromCookie());
        const accountChanged = () =>
          resolveTenantBusinessId() !== businessId ||
          readTokenUserId(readTokenFromCookie()) !== deviceUser;
        set({ loading: true, error: null, errorKey: null });
        // Sign-out, rehydration or another sign-in supersedes this request.
        const pending = get();
        try {
          const data = await userClient.verifyPOSUserPIN({
            locationId: String(locationId),
            userId: String(userId),
            pin: normalizedPin,
            terminalId: registerAt(locationId),
          });
          const employee = readEmployee(data, 'pin');
          if (
            get() !== pending ||
            !businessId ||
            !deviceUser ||
            !employee ||
            employee.id !== String(userId) ||
            employee.locationId !== locationId ||
            accountChanged()
          ) {
            throw sessionUnavailable();
          }
          set({ employee, isActive: true, loading: false, error: null });
        } catch (err) {
          if (get() !== pending) throw sessionUnavailable();
          if (accountChanged()) {
            const refusal = sessionUnavailable();
            withPersistenceSuppressed(() =>
              set({
                loading: false,
                employee: null,
                isActive: false,
                error: refusal.message,
                errorKey: refusal.key,
              })
            );
            throw refusal;
          }
          // The register or its location is gone, so the till is set up again.
          const isGone = hasStatus(err, 404);
          if (isGone) useTerminalContextStore.getState().clearTerminalContext();
          // A wrong PIN is a 401. A 403 is about the device's account or the
          // employee's location, so trying the PIN again would never help.
          if (isForbidden(err) || err instanceof TranslatableError) {
            const refusal =
              err instanceof TranslatableError
                ? err
                : isNotAssigned(err)
                  ? new TranslatableError(NOT_ASSIGNED_ERROR, 'login.pin.notAssigned')
                  : new TranslatableError(DEVICE_NO_ACCESS_ERROR, 'login.pin.deviceNoAccess');
            set({
              loading: false,
              employee: null,
              isActive: false,
              error: refusal.message,
              errorKey: refusal.key,
            });
            throw refusal;
          }
          const error = isGone ? null : 'Incorrect PIN';
          set({ loading: false, employee: null, isActive: false, error });
          throw err;
        }
      },

      moveToRegister: async (locationId, terminalId) => {
        const { employee } = get();
        // At another location the PIN is asked for again (usePinSignInExpiry).
        if (!employee?.operatorToken || employee.locationId !== locationId) return;
        try {
          const { operatorToken } = await userClient.pinRegister({
            operatorToken: employee.operatorToken,
            terminalId: String(terminalId),
          });
          // Someone may have signed out or chosen yet another register meanwhile.
          const isStillThere = useTerminalContextStore.getState().terminalId === terminalId;
          if (operatorToken && isStillThere && get().employee === employee) {
            set({ employee: { ...employee, operatorToken } });
          }
        } catch {
          // The sign-in stays good. Its lines name the earlier register until the next PIN.
        }
      },

      endSession: () => {
        // Queued first: clearing the session is what sends the waiting sign-outs.
        queueSignOut(get().employee?.operatorToken);
        set({ employee: null, isActive: false, loading: false, error: null, errorKey: null });
      },

      clearError: () => {
        if (!get().loading) set({ error: null, errorKey: null });
      },
    }),
    {
      name: 'employee-session',
      storage: posBusinessStorage,
      skipHydration: true,
      merge: (saved, current) => {
        const wasActive = isRecord(saved) && saved.isActive === true;
        const employee = wasActive ? readEmployee(saved.employee, 'storage') : null;
        // The sign-in ended while the till was closed, so nothing else says so.
        if (wasActive && !employee && isRecord(saved.employee)) {
          queueSignOut(trimmedText(saved.employee.operatorToken));
        }
        return {
          ...current,
          employee,
          isActive: employee !== null,
          loading: false,
          error: null,
          errorKey: null,
        };
      },
      onRehydrateStorage: () => (state) => {
        // A sign-in that ended must not come back when the till opens again.
        if (state && !state.employee) {
          useEmployeeSessionStore.setState({ employee: null, isActive: false });
        }
      },
      partialize: (state) => ({
        employee: state.employee,
        isActive: state.isActive,
      }),
    }
  )
);
