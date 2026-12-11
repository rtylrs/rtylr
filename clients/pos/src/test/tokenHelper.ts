import { resetBusinessContextForTests } from '@voxire/api';

export function makeTestJwt(payload: Record<string, unknown>, sig = 'sig'): string {
  const encoded = btoa(JSON.stringify(payload))
    .replace(/\+/g, '-')
    .replace(/\//g, '_')
    .replace(/=+$/, '');
  return `eyJhbGciOiJub25lIn0.${encoded}.${sig}`;
}

export function setTestBusinessToken(businessId: number | string, userId = 1): string {
  const token = makeTestJwt({ user_id: userId, business_id: Number(businessId) }, `sig-${businessId}`);
  document.cookie = `token=${token}; path=/`;
  return token;
}

export function clearTestBusinessToken(): void {
  document.cookie = 'token=; Expires=Thu, 01 Jan 1970 00:00:00 GMT; Max-Age=0; path=/';
  resetBusinessContextForTests();
}
