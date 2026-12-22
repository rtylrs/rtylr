import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { useTerminalContextStore } from '../../shared/stores/terminalContextStore';
import { useUserStore } from '../../shared/stores/userStore';
import { setTestBusinessToken } from '../../test/tokenHelper';

export function signInForClose(sessionId: number, userId = '8', accountId = 1, businessId = 101) {
  setTestBusinessToken(businessId, accountId);
  useUserStore.setState({ userId: String(accountId), businessId: String(businessId) });
  useTerminalContextStore.getState().setTerminalContext(4, 2, String(businessId));
  useRegisterSessionStore.getState().setActiveSession({ id: sessionId, openingFloat: 100 });
  useEmployeeSessionStore.setState({
    isActive: true,
    employee: {
      id: userId,
      posUserId: '70',
      locationId: 4,
      name: 'Sara',
      role: 'cashier',
      capabilities: { canVoid: false, canRefund: false, canOpenDrawer: false, canApplyDiscount: false, maxDiscountPct: 0 },
      operatorToken: 'test-operator',
      operatorTokenExpiresAt: new Date(Date.now() + 8 * 60 * 60_000).toISOString(),
    },
  });
}
