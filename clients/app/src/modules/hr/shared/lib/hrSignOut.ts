import { signOutPortal } from '../../../../shared/services/workspaceSession';

export function signOutFromHR(): void {
  void signOutPortal('hr', { disablePush: false });
}
