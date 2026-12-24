import { useUserStore } from '../stores/userStore';

/**
 * Whether the signed-in user is still working in this business. A read or a
 * save started before a business switch must not land in the new business.
 */
export function isCurrentBusiness(businessId: string): boolean {
  const user = useUserStore.getState().user;
  return (
    user?.effectiveAccess?.businessId === businessId &&
    (user.businessId == null || String(user.businessId) === businessId)
  );
}
