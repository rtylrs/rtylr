import { useCallback, useEffect, useRef, useState } from 'react';
import { getOneKitErrorMessage } from '@voxire/api';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useTerminalContextStore } from '../../shared/stores/terminalContextStore';
import { fetchCustomerStatement, type CustomerStatement } from './statementApi';

export interface StatementPeriod {
  from: string;
  /** Empty for everything up to now. */
  to: string;
}

export interface CustomerStatementState {
  statement: CustomerStatement | null;
  loading: boolean;
  /** The server's reason, or an empty string when it gave none. */
  error: string | null;
  /** The period holds more than one statement takes, so reading it again cannot help. */
  tooLong: boolean;
  /** The statement does not match Finance, so the server would not show it. */
  mismatch: boolean;
  /** False on a device that is not set up as a register yet. */
  hasRegister: boolean;
  reload: () => void;
}

/** The server's answer for a period it will not cut short. */
const TOO_LONG = 422;
/** The server's answer for a statement that does not match the balances. */
const MISMATCH = 409;

function hasStatus(e: unknown, status: number): boolean {
  return Boolean(e && typeof e === 'object' && 'statusCode' in e && e.statusCode === status);
}

export function useCustomerStatement(
  customerId: string,
  { from, to }: StatementPeriod
): CustomerStatementState {
  const locationId = useTerminalContextStore((s) => s.locationId);
  const operatorToken = useEmployeeSessionStore((s) => s.employee?.operatorToken ?? null);
  const [statement, setStatement] = useState<CustomerStatement | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [tooLong, setTooLong] = useState(false);
  const [mismatch, setMismatch] = useState(false);
  // A slower read for an earlier period never replaces the current one.
  const generation = useRef(0);

  const load = useCallback(async (): Promise<void> => {
    const current = ++generation.current;
    setStatement(null);
    setError(null);
    setTooLong(false);
    setMismatch(false);
    if (!locationId) {
      setLoading(false);
      return;
    }
    setLoading(true);
    try {
      const read = await fetchCustomerStatement({ locationId, customerId, from, to, operatorToken });
      if (current === generation.current) setStatement(read);
    } catch (e) {
      if (current === generation.current) {
        setError(getOneKitErrorMessage(e, ''));
        setTooLong(hasStatus(e, TOO_LONG));
        setMismatch(hasStatus(e, MISMATCH));
      }
    } finally {
      if (current === generation.current) setLoading(false);
    }
  }, [locationId, customerId, from, to, operatorToken]);

  useEffect(() => {
    void load();
    return () => {
      generation.current += 1;
    };
  }, [load]);

  return {
    statement,
    loading,
    error,
    tooLong,
    mismatch,
    hasRegister: Boolean(locationId),
    reload: () => void load(),
  };
}
