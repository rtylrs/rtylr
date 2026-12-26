import React, { useState, useEffect, useMemo, useCallback, useRef } from 'react';
import { useNavigate } from '@tanstack/react-router';
import { useTranslation } from 'react-i18next';
import { FaGoogle } from 'react-icons/fa';

import { useUserStore } from '../../shared/stores/userStore';
import { useLogin } from '../../shared/hooks/useAuth';
import { useHistoryState } from '../../shared/hooks/useHistoryState';
import { GOOGLE_SIGN_IN_ENABLED, startGoogleLogin } from '../../shared/lib/social';
import notify from '../../shared/lib/notify/notify';
import { Button, HelmetContainer } from '@voxire/components';
import AuthShell from '../../shared/components/AuthShell';
import {
  AuthAlert,
  AuthDivider,
  AuthField,
  AuthPasswordField,
  authLinkClass,
} from '../../shared/components/AuthField';

import { getCookie } from '@voxire/auth';
import { useEmailField } from '../../shared/hooks/useEmailField';
import { resolveSignInDestination } from '../../shared/lib/signInDestination';

const Login: React.FC = (): React.JSX.Element => {
  const navigate = useNavigate();
  const { t } = useTranslation();
  const { isAuthenticated, loading, error, clearError } = useUserStore();
  const loginMutation = useLogin();

  // A page that already knows who is signing in passes the email along.
  const { signInEmail: knownEmail = '', invited = false } = useHistoryState();
  const {
    email,
    setEmail,
    invalid: emailInvalid,
    error: emailError,
    reveal,
  } = useEmailField(knownEmail);
  const [password, setPassword] = useState('');

  const redirectParam = useMemo((): string | null => {
    const params = new URLSearchParams(window.location.search);
    return params.get('redirect');
  }, []);

  // A successful login triggers both the mutation callback and the store effect.
  const redirectStarted = useRef(false);
  const redirectTo = useCallback(async (): Promise<void> => {
    if (redirectStarted.current) return;
    redirectStarted.current = true;
    window.location.href = await resolveSignInDestination({
      redirect: redirectParam,
      returnTo: new URLSearchParams(window.location.search).get('returnTo'),
    });
  }, [redirectParam]);

  // Back can restore this page as it was left, with the redirect already started.
  useEffect((): (() => void) => {
    const handlePageShow = (event: PageTransitionEvent): void => {
      if (event.persisted) redirectStarted.current = false;
    };
    window.addEventListener('pageshow', handlePageShow);
    return () => window.removeEventListener('pageshow', handlePageShow);
  }, []);

  const handleSubmit = (): void => {
    if (loading || redirectStarted.current) return;
    if (emailInvalid) {
      reveal();
      return;
    }
    loginMutation.mutate({ email, password }, { onSuccess: () => void redirectTo() });
  };

  const handleGoogleLogin = async (): Promise<void> => {
    try {
      await startGoogleLogin(
        redirectParam,
        undefined,
        new URLSearchParams(window.location.search).get('returnTo')
      );
    } catch {
      notify.error(t('auth.common.socialUnavailable'));
    }
  };

  useEffect((): void => {
    const params = new URLSearchParams(window.location.search);
    if (params.get('error') === 'oauth_failed') {
      notify.error(t('auth.common.socialUnavailable'));
    }
  }, [t]);

  useEffect((): void => {
    clearError();
  }, [clearError]);

  useEffect((): void => {
    const hasToken = !!getCookie('token');
    if (isAuthenticated && hasToken) {
      void redirectTo();
    }
  }, [isAuthenticated, redirectTo]);

  const errorMessage = error ? t('auth.login.genericError') : null;

  const title = t('auth.login.title');
  const subtitle = t('auth.login.subtitle');

  return (
    <>
      <HelmetContainer title={t('auth.login.metaTitle')} />
      <AuthShell
        title={title}
        subtitle={subtitle}
        footer={
          !invited && (
            <p className="text-center">
              {t('auth.login.noAccount')}{' '}
              <button
                type="button"
                className={authLinkClass}
                onClick={() => {
                  // Signing up instead finishes where signing in would have.
                  const current = new URLSearchParams(window.location.search);
                  const next = new URLSearchParams();
                  for (const key of ['redirect', 'returnTo']) {
                    const value = current.get(key);
                    if (value) next.set(key, value);
                  }
                  const query = next.toString();
                  void navigate({ to: query ? `/register?${query}` : '/register' });
                }}
              >
                {t('auth.login.createOne')}
              </button>
            </p>
          )
        }
      >
        <form
          onSubmit={(e) => {
            e.preventDefault();
            handleSubmit();
          }}
          className="flex flex-col gap-4"
        >
          <AuthField
            id="login-email"
            label={t('auth.common.email')}
            type="email"
            placeholder={t('auth.login.emailPlaceholder')}
            autoComplete="username"
            inputMode="email"
            value={email}
            onChange={(e) => setEmail(e.target.value)}
            onBlur={reveal}
            autoFocus={!knownEmail}
            required
            error={emailError}
            reserveErrorSpace
          />

          <AuthPasswordField
            id="login-password"
            label={t('auth.common.password')}
            labelAside={
              <button
                type="button"
                className="text-xs text-[#111]/55 hover:text-[#111] transition-colors"
                onClick={() => navigate({ to: '/password-reset' })}
              >
                {t('auth.login.forgotPassword')}
              </button>
            }
            placeholder={t('auth.login.passwordPlaceholder')}
            autoComplete="current-password"
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            autoFocus={!!knownEmail}
            required
          />

          {errorMessage && <AuthAlert>{errorMessage}</AuthAlert>}

          <Button
            type="submit"
            variant="primary"
            className="auth-submit-button"
            fullWidth
            loading={loading}
            height={44}
          >
            {t('auth.login.submit')}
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

export default Login;
