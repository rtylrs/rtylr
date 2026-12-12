import { useEffect } from 'react';
import { pinSignInRemainingMs, useEmployeeSessionStore } from '../stores/employeeSessionStore';
import { useTerminalContextStore } from '../stores/terminalContextStore';

// Signs the employee out when their PIN sign-in expires, so the next Register
// entry is never sent with a token the server would refuse. The PIN screen
// then asks for the PIN again and a fresh token is issued.
//
// A PIN sign-in also belongs to one location: when the till is moved to
// another one, the employee signs in again there instead of every entry being
// refused as "for another location".
export function usePinSignInExpiry(): void {
  const employee = useEmployeeSessionStore((s) => s.employee);
  const endSession = useEmployeeSessionStore((s) => s.endSession);
  const tillLocationId = useTerminalContextStore((s) => s.locationId);

  useEffect(() => {
    if (employee && tillLocationId !== null && employee.locationId !== tillLocationId) {
      endSession();
      return;
    }
    const remaining = pinSignInRemainingMs(employee, Date.now());
    if (remaining === null) return;
    if (remaining === 0) {
      endSession();
      return;
    }
    const timer = window.setTimeout(() => endSession(), remaining);
    return () => window.clearTimeout(timer);
  }, [employee, endSession, tillLocationId]);
}
