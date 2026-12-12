import { useEffect } from 'react';
import { pinSignInRemainingMs, useEmployeeSessionStore } from '../stores/employeeSessionStore';

// Signs the employee out when their PIN sign-in expires, so the next Register
// entry is never sent with a token the server would refuse. The PIN screen
// then asks for the PIN again and a fresh token is issued.
export function usePinSignInExpiry(): void {
  const employee = useEmployeeSessionStore((s) => s.employee);
  const endSession = useEmployeeSessionStore((s) => s.endSession);

  useEffect(() => {
    const remaining = pinSignInRemainingMs(employee, Date.now());
    if (remaining === null) return;
    if (remaining === 0) {
      endSession();
      return;
    }
    const timer = window.setTimeout(() => endSession(), remaining);
    return () => window.clearTimeout(timer);
  }, [employee, endSession]);
}
