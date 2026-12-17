import React, { useState, useEffect, useRef } from 'react';
import { Trans, useTranslation } from 'react-i18next';
import { useParams, useNavigate } from '@tanstack/react-router';
import { AlertCircle } from 'lucide-react';
import { Button, HelmetContainer } from '@voxire/components';
import AuthShell from '../../shared/components/AuthShell';
import { createOneKitClient, getOneKitErrorMessage } from '@voxire/api';
import { getCookie, holdSession } from '@voxire/auth';
import { InvitationsServiceClient } from '@voxire/voxie/hub/team/invitations/v1/client';
import { ApiError, AuthServiceClient } from '@voxire/voxie/common/auth/v1/client';
import type { InviteAcceptRequest } from '@voxire/voxie/common/auth/v1/types';
import { UserServiceClient } from '@voxire/voxie/hub/user/v1/client';
import { isStrongPassword } from '../../shared/lib/validation';
import { resolveSignInDestination } from '../../shared/lib/signInDestination';
import { useLogin } from '../../shared/hooks/useAuth';
import { useHistoryState } from '../../shared/hooks/useHistoryState';
import { useUserStore } from '../../shared/stores/userStore';
import { AuthAlert, authInputClass } from '../../shared/components/AuthField';

const invitationsClient = createOneKitClient(InvitationsServiceClient, 'auth');
const authClient = createOneKitClient(AuthServiceClient, 'auth');
const userClient = createOneKitClient(UserServiceClient, 'auth');

type Step = 'checking' | 'invalid' | 'form' | 'signingIn' | 'passwordSet';

/** The server answered and said no: the invitation is still open. */
const isRefusal = (error: unknown): boolean =>
  error instanceof ApiError && error.statusCode >= 400 && error.statusCode < 500;

const sameEmail = (a: string, b: string): boolean =>
  a.trim().toLowerCase() === b.trim().toLowerCase();

const InviteAccept: React.FC = () => {
  const { t } = useTranslation();
  const { token } = useParams({ strict: false });
  const navigate = useNavigate();

  const signIn = useLogin();
  const signOutHere = useUserStore((s) => s.logout);
  // Left on this page's history entry once its password is set. The link is
  // spent from then on, so a refresh or Back must not check it again.
  const { invitePasswordSet: passwordSet = false, signInEmail: acceptedEmail = '' } =
    useHistoryState();

  const [step, setStep] = useState<Step>(passwordSet ? 'passwordSet' : 'checking');
  const [email, setEmail] = useState(acceptedEmail);
  const [signedInEmail, setSignedInEmail] = useState('');
  const [licensedAppIds, setLicensedAppIds] = useState<string[]>([]);
  const [password, setPassword] = useState('');
  const [confirmPassword, setConfirmPassword] = useState('');
  const [showPassword, setShowPassword] = useState(false);
  const [showConfirmPassword, setShowConfirmPassword] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const checkedToken = useRef<string | null>(null);

  useEffect(() => {
    if (!token || passwordSet || checkedToken.current === token) return;
    checkedToken.current = token;
    const answer = (next: Step): void =>
      setStep((current) => (current === 'checking' ? next : current));
    invitationsClient
      .verifyInvite({ token })
      .then((res) => {
        if (res.valid) {
          setEmail(res.email || '');
          setLicensedAppIds(res.licensedAppIds ?? []);
        }
        answer(res.valid ? 'form' : 'invalid');
      })
      .catch(() => answer('invalid'));
  }, [token, passwordSet]);

  useEffect(() => {
    if (passwordSet || !getCookie('token')) return;
    userClient
      .getMe({})
      .then((res) => setSignedInEmail(res.email || ''))
      .catch(() => undefined);
  }, [passwordSet]);

  const handleSubmit = async () => {
    if (!isStrongPassword(password)) {
      setError(
        'Password must be at least 8 characters and include uppercase, lowercase, and numbers'
      );
      return;
    }
    if (password !== confirmPassword) {
      setError('Passwords do not match');
      return;
    }

    setLoading(true);
    setError(null);

    // With no answer from the server, whoever is signed in here stays signed in.
    try {
      const { valid } = await invitationsClient.verifyInvite({ token: token ?? '' });
      if (!valid) {
        setStep('invalid');
        return;
      }
    } catch {
      setError(t('auth.invite.notReached'));
      setLoading(false);
      return;
    }

    // Nobody stays signed in here while the password is being set: if the page
    // closes before the answer, the next visit must not open someone else's account.
    const previous = holdSession();
    try {
      const request: InviteAcceptRequest = { token: token ?? '', password };
      await authClient.inviteAccept(request);
    } catch (err) {
      if (isRefusal(err)) {
        previous.restore();
      } else {
        previous.revoke();
        signOutHere();
        setSignedInEmail('');
      }
      setError(getOneKitErrorMessage(err, t('auth.invite.genericError')));
      setLoading(false);
      return;
    }

    previous.revoke();
    signOutHere();
    setStep('signingIn');
    void navigate({
      to: '/invite/$token',
      params: { token: token ?? '' },
      replace: true,
      state: { invitePasswordSet: true, signInEmail: email },
    });

    try {
      await signIn.mutateAsync({ email, password });
      window.location.replace(await resolveSignInDestination({ redirect: null, returnTo: null }));
    } catch {
      setStep('passwordSet');
    }
  };

  const openSignIn = (): void => {
    signOutHere();
    void navigate({ to: '/', replace: true, state: { signInEmail: email } });
  };

  if (step === 'checking' || step === 'signingIn') {
    return (
      <AuthShell
        title={step === 'checking' ? t('auth.invite.verifying') : t('auth.callback.signingIn')}
        subtitle={t('auth.invite.pleaseWait')}
      >
        <div className="flex justify-center py-8">
          <div className="h-6 w-6 border-2 border-[#111] border-t-transparent rounded-full animate-spin" />
        </div>
      </AuthShell>
    );
  }

  // Invalid/expired token
  if (step === 'invalid') {
    return (
      <AuthShell
        title={t('auth.invite.invalidTitle')}
        subtitle={t('auth.invite.invalidBody')}
        footer={
          <p className="text-sm text-[#666]">
            <button
              type="button"
              className="text-[#111] font-medium underline decoration-black/25 hover:decoration-black/70 underline-offset-2"
              onClick={() => navigate({ to: '/' })}
            >
              {t('auth.common.goToSignIn')}
            </button>
          </p>
        }
      >
        <div
          className="flex items-start gap-2 rounded-lg border border-red-200 bg-red-50 px-3 py-2.5"
          role="alert"
        >
          <AlertCircle className="h-4 w-4 text-red-500 mt-0.5 shrink-0" />
          <p className="text-xs text-red-600 leading-relaxed">{t('auth.invite.askAdmin')}</p>
        </div>
      </AuthShell>
    );
  }

  if (step === 'passwordSet') {
    return (
      <AuthShell title={t('auth.invite.allSet')} subtitle={t('auth.invite.passwordSet')}>
        <Button
          variant="primary"
          className="auth-submit-button"
          fullWidth
          height={40}
          onClick={openSignIn}
        >
          {t('auth.common.signIn')}
        </Button>
      </AuthShell>
    );
  }

  // Set password form
  return (
    <>
      <HelmetContainer title={t('auth.invite.metaTitle')} />
      <AuthShell
        title={t('auth.invite.setPasswordTitle')}
        subtitle={`You've been invited to join rtylr${licensedAppIds.length > 0 ? ` (${licensedAppIds.join(', ')})` : ''}${email ? ` as ${email}` : ''}.`}
      >
        <form
          onSubmit={(e) => {
            e.preventDefault();
            handleSubmit();
          }}
          className="flex flex-col gap-4"
        >
          {signedInEmail && !sameEmail(signedInEmail, email) && (
            <AuthAlert tone="info">
              <Trans
                t={t}
                i18nKey="auth.invite.signedInAs"
                values={{ email: signedInEmail }}
                components={{ account: <bdi className="font-medium text-[#111]" /> }}
              />
            </AuthAlert>
          )}

          {/* Password */}
          <div className="flex flex-col gap-1.5">
            <label htmlFor="invite-password" className="text-sm font-medium text-[#111]">
              {t('auth.common.password')}
            </label>
            <div className="relative">
              <input
                id="invite-password"
                type={showPassword ? 'text' : 'password'}
                placeholder={t('auth.common.atLeastEight')}
                autoComplete="new-password"
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                autoFocus
                required
                className={authInputClass}
              />
              <button
                type="button"
                onClick={() => setShowPassword((v) => !v)}
                aria-label={showPassword ? 'Hide password' : 'Show password'}
                className="absolute right-2.5 top-1/2 -translate-y-1/2 text-[#999] hover:text-[#666] text-xs font-medium min-h-[36px] px-1 flex items-center"
              >
                {showPassword ? 'Hide' : 'Show'}
              </button>
            </div>
          </div>

          {/* Confirm password */}
          <div className="flex flex-col gap-1.5">
            <label htmlFor="invite-confirm" className="text-sm font-medium text-[#111]">
              {t('auth.common.confirmPassword')}
            </label>
            <div className="relative">
              <input
                id="invite-confirm"
                type={showConfirmPassword ? 'text' : 'password'}
                placeholder={t('auth.common.repeatPassword')}
                autoComplete="new-password"
                value={confirmPassword}
                onChange={(e) => setConfirmPassword(e.target.value)}
                required
                className={authInputClass}
              />
              <button
                type="button"
                onClick={() => setShowConfirmPassword((v) => !v)}
                aria-label={showConfirmPassword ? 'Hide confirm password' : 'Show confirm password'}
                className="absolute right-2.5 top-1/2 -translate-y-1/2 text-[#999] hover:text-[#666] text-xs font-medium min-h-[36px] px-1 flex items-center"
              >
                {showConfirmPassword ? 'Hide' : 'Show'}
              </button>
            </div>
          </div>

          {/* Error */}
          {error && (
            <div
              className="flex items-start gap-2 rounded-lg border border-red-200 bg-red-50 px-3 py-2.5"
              role="alert"
            >
              <AlertCircle className="h-4 w-4 text-red-500 mt-0.5 shrink-0" />
              <p className="text-xs text-red-600 leading-relaxed">{error}</p>
            </div>
          )}

          {/* Submit */}
          <Button
            type="submit"
            variant="primary"
            className="auth-submit-button"
            fullWidth
            loading={loading}
            height={40}
          >
            {t('auth.invite.submitJoin')}
          </Button>
        </form>
      </AuthShell>
    </>
  );
};

export default InviteAccept;
