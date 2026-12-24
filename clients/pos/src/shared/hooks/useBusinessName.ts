import { useSettingsStore } from '../stores/settingsStore';
import { businessAccountName, businessDisplayName, useUserStore } from '../stores/userStore';

/** The name on receipts: the till's own, which the site name replaces at start, else the workspace's. */
export function useBusinessName(): string | undefined {
  const typed = useSettingsStore((s) => s.business.name.trim());
  // A profile kept from another workspace must not name this one's receipts.
  const profile = useUserStore((s) =>
    s.businessProfile?.id === s.businessId ? s.businessProfile : null
  );
  return typed || businessDisplayName(profile) || businessAccountName(profile);
}
