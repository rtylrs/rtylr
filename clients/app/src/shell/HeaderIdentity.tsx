import type { StoredUser } from '../shared/stores/userStore';

export function HeaderIdentity({ user }: { user?: StoredUser | null }) {
  const business = user?.businessName?.trim();
  const name = user?.fullName?.trim();
  if (!business && !name) return null;

  return (
    <div className="portal-header-identity">
      {business && <bdi title={business}>{business}</bdi>}
      {business && name && <span aria-hidden="true">·</span>}
      {name && <bdi title={name}>{name}</bdi>}
    </div>
  );
}
