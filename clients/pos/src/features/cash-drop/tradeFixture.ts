import { useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import { useTerminalContextStore } from '../../shared/stores/terminalContextStore';
import { clearTestBusinessToken } from '../../test/tokenHelper';
import { activeCloseScope } from '../close-session/closeIdentity';
import { signInForClose } from '../close-session/closeTestIdentity';
import { adoptDrawer } from '../open-session/registerDiscovery';

export function openTradeDrawer(id = 10, employee = '3', branch = 1, token = 'signed.employee.token', business = 101, account = 1) {
  clearTestBusinessToken();
  signInForClose(id, employee, account, business);
  useTerminalContextStore.getState().setTerminalContext(branch, 2, String(business));
  useEmployeeSessionStore.setState(({ employee }) => ({
    employee: employee && { ...employee, locationId: branch, operatorToken: token },
  }));
  const scope = activeCloseScope();
  if (!scope) throw new Error('Missing drawer fixture');
  adoptDrawer(scope, 100);
  return scope;
}

export function resetTradeDrawer() {
  clearTestBusinessToken();
  localStorage.clear();
  useCashMovementQueueStore.setState({ queue: [] });
  useSessionCloseQueueStore.setState({ queue: [], receipts: [] });
}
