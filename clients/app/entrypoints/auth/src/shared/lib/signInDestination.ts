import { createOneKitClient } from '@voxire/api';
import { hasEffectiveAppAccess, parseEffectiveAccess } from '@voxire/auth';
import { APP_URLS, PORTAL_URL, resolvePortalReturn } from '@voxire/config';
import { UserServiceClient } from '@voxire/voxie/hub/user/v1/client';
import { verifyEmailPath } from '../../features/email-verification/verifyEmailPath';

const userClient = createOneKitClient(UserServiceClient, 'auth');

type KnownAppId = keyof typeof APP_URLS;

export interface SignInTarget {
  /** The app the person was headed for, from `?redirect=`. */
  redirect: string | null;
  /** The Portal page they were on, from `?returnTo=`. */
  returnTo: string | null;
}

/** Where the person who has just signed in goes next. */
export async function resolveSignInDestination({
  redirect,
  returnTo,
}: SignInTarget): Promise<string> {
  try {
    const res = await userClient.getMe({});
    const provisioningStatus = res.provisioningStatus;
    // Nothing past /users/me answers an account whose email is unverified, so
    // it waits on the verification screen before any destination.
    if (provisioningStatus?.emailVerified === false) {
      return verifyEmailPath({ email: res.email, redirect, returnTo });
    }
    // MFA is resolved before any destination is chosen, including an explicit
    // `redirect` param. Honouring that param first let a user who owes MFA
    // enrolment name another app and skip the Portal enrolment gate entirely.
    if (
      provisioningStatus?.mfaRequired &&
      (!provisioningStatus.mfaEnrolled || !provisioningStatus.mfaVerified)
    ) {
      return PORTAL_URL;
    }
    // Honor an explicit destination only when the resolved tenant access
    // grants it. A stale or unauthorized redirect always returns to Portal.
    if (redirect === 'dash' || redirect === 'portal') {
      return resolvePortalReturn(returnTo);
    }
    if (
      redirect &&
      redirect in APP_URLS &&
      hasEffectiveAppAccess(parseEffectiveAccess(res.effectiveAccess), redirect)
    ) {
      return APP_URLS[redirect as KnownAppId] as string;
    }
    // Portal is the home for every signed-in member. App access never chooses
    // a default destination.
    return PORTAL_URL;
  } catch {
    // Fail closed: if MFA state cannot be read, send the user to Portal rather
    // than to a redirect target that may be behind the gate.
    return PORTAL_URL;
  }
}
