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
  /** False on a device that is not set up as a register yet. */
  hasRegister: boolean;
  reload: () => void;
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
  // A slower read for an earlier period never replaces the current one.
  const generation = useRef(0);

  const load = useCallback(async (): Promise<void> => {
    const current = ++generation.current;
    setStatement(null);
    setError(null);
    if (!locationId) {
      setLoading(false);
      return;
    }
    setLoading(true);
    try {
      const read = await fetchCustomerStatement({ locationId, customerId, from, to, operatorToken });
      if (current === generation.current) setStatement(read);
    } catch (e) {
      if (current === generation.current) setError(getOneKitErrorMessage(e, ''));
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
    hasRegister: Boolean(locationId),
    reload: () => void load(),
  };
}
