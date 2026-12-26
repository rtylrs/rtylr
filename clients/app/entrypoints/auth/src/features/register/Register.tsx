import React, { useEffect, useMemo, useRef, useState } from 'react';
import { Trans, useTranslation } from 'react-i18next';
import { useNavigate } from '@tanstack/react-router';
import { FaGoogle } from 'react-icons/fa';
import { APP_CONFIG, APP_URLS, PORTAL_URL, resolvePortalReturn } from '@voxire/config';

import notify from '../../shared/lib/notify/notify';
import { useUserStore } from '../../shared/stores/userStore';
import { useRegisterRestaurant, checkEmailExists } from '../../shared/hooks/useAuth';
import { GOOGLE_SIGN_IN_ENABLED, startGoogleLogin } from '../../shared/lib/social';
import { Button, HelmetContainer } from '@voxire/components';
import AuthShell from '../../shared/components/AuthShell';
import {
  AuthAlert,
  AuthDivider,
  AuthField,
  AuthPasswordField,
  authLinkClass,
} from '../../shared/components/AuthField';
import PasswordStrengthMeter from '../../shared/components/PasswordStrengthMeter';
import { getCookie } from '@voxire/auth';
import { getPasswordMatchError, isEmail, isStrongPassword } from '../../shared/lib/validation';
import { useEmailField } from '../../shared/hooks/useEmailField';
import { verifyEmailPath } from '../email-verification/verifyEmailPath';

const DEFAULT_SIGNUP_PLAN_SLUG = 'free';

type RedirectableAppId = keyof typeof APP_CONFIG;

function getRedirectAppId(value: string | null): RedirectableAppId | null {
  if (value && Object.prototype.hasOwnProperty.call(APP_CONFIG, value)) {
    return value as RedirectableAppId;
  }
  return null;
}

// A Portal page to come back to rides along as `returnTo`, as it does on sign-in.
function getRedirectUrl(appId: RedirectableAppId | null, returnTo: string | null): string {
  if (appId === 'dash') return resolvePortalReturn(returnTo);
  return appId ? (APP_URLS[appId] as string) : PORTAL_URL;
}

function signInPath(redirect: string | null, returnTo: string | null): string {
  const params = new URLSearchParams();
  if (redirect) params.set('redirect', redirect);
  if (returnTo) params.set('returnTo', returnTo);
  const query = params.toString();
  return query ? `/?${query}` : '/';
}

const searchParam = (key: string): string =>
  new URLSearchParams(window.location.search).get(key)?.trim() ?? '';

// ── Register ────────────────────────────────────────────────────────────────

const Register: React.FC = (): React.JSX.Element => {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const [name, setName] = useState('');
  // A link that signs a venue up (the pager setup's) can fill these in.
  const [businessName, setBusinessName] = useState(() => searchParam('businessName'));
  const {
    email,
    setEmail,
    invalid: emailInvalid,
    error: emailError,
    reveal: revealEmailError,
  } = useEmailField(searchParam('email'));
  const [password, setPassword] = useState('');
  const [confirmPassword, setConfirmPassword] = useState('');
  const [emailTaken, setEmailTaken] = useState(false);
  const matchError = getPasswordMatchError(password, confirmPassword);

  // Check email availability once the field is filled and well-formed, so the
  // user sees "email already exists" before submitting. A sequence counter
  // guards against out-of-order responses: only the newest lookup may update
  // `emailTaken`, otherwise a slow response for a previous email could
  // wrongly disable submission.
  const emailCheckSeq = useRef(0);
  const checkEmailAvailable = async (): Promise<void> => {
    if (!isEmail(email)) return;
    const seq = ++emailCheckSeq.current;
    try {
      const { exists } = await checkEmailExists(email);
      // Optional on the response. An answer that did not arrive is not a
      // reason to tell the user their email is taken.
      if (seq === emailCheckSeq.current) setEmailTaken(exists ?? false);
    } catch {
      // never block signup on a lookup failure
      if (seq === emailCheckSeq.current) setEmailTaken(false);
    }
  };
  const tooLong = new TextEncoder().encode(password).length > 72;
  const validPassword = isStrongPassword(password) && !tooLong;
  const { isAuthenticated, loading, error, clearError } = useUserStore();
  const registerMutation = useRegisterRestaurant();

  const redirectParam = useMemo((): RedirectableAppId | null => {
    const params = new URLSearchParams(window.location.search);
    return getRedirectAppId(params.get('redirect'));
  }, []);
  const returnTo = useMemo(
    (): string | null => new URLSearchParams(window.location.search).get('returnTo'),
    []
  );

  // The store flips to signed-in while the mutation settles. Without this the
  // already-signed-in redirect below would beat the verification screen to the
  // portal.
  const registeringRef = useRef(false);

  // Back can restore this page as it was left, after the account was created.
  // A request still pending keeps the guard: its own answer moves on or resets it.
  useEffect((): (() => void) => {
    const handlePageShow = (event: PageTransitionEvent): void => {
      if (event.persisted && !useUserStore.getState().loading) registeringRef.current = false;
    };
    window.addEventListener('pageshow', handlePageShow);
    return () => window.removeEventListener('pageshow', handlePageShow);
  }, []);

  const handleRegister = (): void => {
    if (registeringRef.current || loading || !validPassword) return;
    if (password !== confirmPassword) {
      notify.error(t('auth.reset.passwordsDoNotMatch'));
      return;
    }
    registeringRef.current = true;
    registerMutation.mutate(
      {
        email,
        password,
        name: name.trim() || email.split('@')[0],
        businessName: businessName.trim(),
        planSlug: DEFAULT_SIGNUP_PLAN_SLUG,
      },
      {
        // A new account stays on sign-in until its email is verified.
        onSuccess: () => {
          window.location.href = verifyEmailPath({
            email,
            sent: true,
            redirect: redirectParam,
            returnTo,
          });
        },
        onError: () => {
          registeringRef.current = false;
        },
      }
    );
  };

  const handleGoogleLogin = async (): Promise<void> => {
    if (!businessName.trim()) {
      notify.error('Enter your business name first');
      return;
    }
    try {
      await startGoogleLogin(redirectParam, businessName.trim(), returnTo);
    } catch {
      notify.error('Social sign-in is currently unavailable');
    }
  };

  useEffect((): void => {
    clearError();
  }, [clearError]);

  useEffect((): void => {
    if (registeringRef.current) return;
    if (isAuthenticated && getCookie('token')) {
      window.location.href = getRedirectUrl(redirectParam, returnTo);
    }
  }, [isAuthenticated, redirectParam, returnTo]);

  const errorMessage =
    error &&
    (typeof error === 'string'
      ? error
      : (error as { message?: string })?.message || 'An error occurred');

  return (
    <>
      <HelmetContainer title={t('auth.register.metaTitle')} />
      <AuthShell
        title={t('auth.register.heading')}
        subtitle={t('auth.register.planNotice')}
        footer={
          <p className="text-center">
            {t('auth.register.haveAccount')}{' '}
            <button
              type="button"
              className={authLinkClass}
              onClick={() => navigate({ to: signInPath(redirectParam, returnTo) })}
            >
              {t('auth.common.signIn')}
            </button>
          </p>
        }
      >
        <form
          onSubmit={(e) => {
            e.preventDefault();
            handleRegister();
          }}
          className="flex flex-col gap-4"
        >
          <AuthField
            id="register-name"
            label={t('auth.common.fullName')}
            type="text"
            placeholder={t('auth.register.namePlaceholder')}
            autoComplete="name"
            value={name}
            onChange={(e) => setName(e.target.value)}
          />

          <AuthField
            id="register-business"
            label={t('auth.common.businessName')}
            type="text"
            placeholder={t('auth.register.businessPlaceholder')}
            value={businessName}
            onChange={(e) => setBusinessName(e.target.value)}
            required
          />

          <AuthField
            id="register-email"
            label={t('auth.common.email')}
            type="email"
            placeholder="you@company.com"
            autoComplete="email"
            value={email}
            onChange={(e) => {
              setEmail(e.target.value);
              if (emailTaken) setEmailTaken(false);
            }}
            inputMode="email"
            onBlur={() => {
              revealEmailError();
              void checkEmailAvailable();
            }}
            required
            error={emailError || (emailTaken ? t('auth.register.emailTaken') : null)}
            reserveErrorSpace
          />

          <div className="flex flex-col gap-2">
            <AuthPasswordField
              id="register-password"
              aria-describedby="register-password-rule"
              aria-invalid={tooLong || undefined}
              label={t('auth.common.password')}
              placeholder={t('auth.common.atLeastEight')}
              autoComplete="new-password"
              value={password}
              onChange={(e) => setPassword(e.target.value)}
              required
            />
            <p id="register-password-rule" className="text-xs text-[#555]" aria-live="polite">
              {tooLong ? t('auth.register.passwordTooLong') : t('auth.invite.passwordRule')}
            </p>
            {validPassword && <PasswordStrengthMeter password={password} />}
          </div>

          <AuthPasswordField
            id="register-confirm"
            label={t('auth.common.confirmPassword')}
            placeholder={t('auth.common.repeatPassword')}
            autoComplete="new-password"
            value={confirmPassword}
            onChange={(e) => setConfirmPassword(e.target.value)}
            required
            error={matchError}
          />

          {errorMessage && <AuthAlert>{errorMessage}</AuthAlert>}

          <p className="text-xs leading-relaxed text-[#111]/50">
            <Trans
              i18nKey="auth.register.legalNotice"
              components={{
                terms: (
                  <a
                    href="https://rtylr.com/legal/terms/"
                    target="_blank"
                    rel="noopener noreferrer"
                    className={authLinkClass}
                  />
                ),
                privacy: (
                  <a
                    href="https://rtylr.com/legal/privacy-policy/"
                    target="_blank"
                    rel="noopener noreferrer"
                    className={authLinkClass}
                  />
                ),
              }}
            />
          </p>

          <Button
            type="submit"
            variant="primary"
            className="auth-submit-button"
            fullWidth
            aria-busy={loading}
            height={44}
            disabled={
              !email ||
              emailInvalid ||
              emailTaken ||
              loading ||
              !validPassword ||
              !!matchError ||
              !businessName.trim()
            }
          >
            <span role="status">
              {loading ? t('auth.register.submitting') : t('auth.register.submit')}
            </span>
          </Button>

          {GOOGLE_SIGN_IN_ENABLED && (
            <>
              <AuthDivider label={t('auth.common.or')} />

              <Button
                type="button"
                variant="outline"
                className="auth-provider-button"
                fullWidth
                height={44}
                onClick={() => void handleGoogleLogin()}
              >
                <span className="inline-flex items-center gap-2">
                  <FaGoogle className="text-[#444]" />
                  {t('auth.common.continueWithGoogle')}
                </span>
              </Button>
            </>
          )}
        </form>
      </AuthShell>
    </>
  );
};

export default Register;
