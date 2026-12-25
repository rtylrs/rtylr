import React, { useState, useEffect, useRef } from 'react';
import { Trans, useTranslation } from 'react-i18next';
import { useParams, useNavigate } from '@tanstack/react-router';
import { Button, HelmetContainer } from '@voxire/components';
import AuthShell from '../../shared/components/AuthShell';
import { createOneKitClient } from '@voxire/api';
import { getCookie, holdSession } from '@voxire/auth';
import { TypedText } from '@voxire/i18n';
import { InvitationsServiceClient } from '@voxire/voxie/hub/team/invitations/v1/client';
import type { VerifyInviteResponse } from '@voxire/voxie/hub/team/invitations/v1/types';
import { ApiError, AuthServiceClient } from '@voxire/voxie/common/auth/v1/client';
import type { InviteAcceptRequest } from '@voxire/voxie/common/auth/v1/types';
import { UserServiceClient } from '@voxire/voxie/hub/user/v1/client';
import { isStrongPassword } from '../../shared/lib/validation';
import { resolveSignInDestination } from '../../shared/lib/signInDestination';
import { useLogin } from '../../shared/hooks/useAuth';
import { useHistoryState } from '../../shared/hooks/useHistoryState';
import { useUserStore } from '../../shared/stores/userStore';
import { AuthAlert, AuthPasswordField } from '../../shared/components/AuthField';

const invitationsClient = createOneKitClient(InvitationsServiceClient, 'auth');
const authClient = createOneKitClient(AuthServiceClient, 'auth');
const userClient = createOneKitClient(UserServiceClient, 'auth');

type Step =
  'checking' | 'notChecked' | 'invalid' | 'accepted' | 'form' | 'signingIn' | 'passwordSet';

/** What the server's word on the link means for this page. */
const stepFor = ({ valid, accepted }: VerifyInviteResponse): Step => {
  if (valid) return 'form';
  return accepted ? 'accepted' : 'invalid';
};

/** The server answered and said no: the invitation is still open. */
const isRefusal = (error: unknown): error is ApiError =>
  error instanceof ApiError && error.statusCode >= 400 && error.statusCode < 500;

const sameEmail = (a: string, b: string): boolean =>
  a.trim().toLowerCase() === b.trim().toLowerCase();

/** A name or an email inside a sentence. */
const SetApart = ({ text }: { text: string }): React.JSX.Element => (
  <TypedText as="bdi" className="font-medium text-[#111]" text={text} />
);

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
  const [businessName, setBusinessName] = useState('');
  const [signedInEmail, setSignedInEmail] = useState('');
  // Someone is signed in here, but the server did not say who.
  const [unnamedAccount, setUnnamedAccount] = useState(false);
  // Nobody is sent to the sign-in page before we know who is signed in here.
  const [whoIsKnown, setWhoIsKnown] = useState(false);
  const [password, setPassword] = useState('');
  const [confirmPassword, setConfirmPassword] = useState('');
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const checkedToken = useRef<string | null>(null);
  // The last try got no answer, so the password may be set already.
  const answerLost = useRef(false);

  useEffect(() => {
    if (!token || step !== 'checking' || checkedToken.current === token) return;
    checkedToken.current = token;
    const answer = (next: Step): void =>
      setStep((current) => (current === 'checking' ? next : current));
    invitationsClient
      .verifyInvite({ token })
      .then((res) => {
        if (res.valid) {
          setEmail(res.email || '');
          setBusinessName(res.businessName || '');
        }
        answer(stepFor(res));
      })
      .catch(() => answer('notChecked'));
  }, [token, step]);

  const checkAgain = (): void => {
    checkedToken.current = null;
    setStep('checking');
  };

  useEffect(() => {
    if (passwordSet || !getCookie('token')) {
      setWhoIsKnown(true);
      return;
    }
    userClient
      .getMe({})
      .then((res) => setSignedInEmail(res.email || ''))
      .catch((failure) =>
        setUnnamedAccount(!(failure instanceof ApiError && failure.statusCode === 401))
      )
      .finally(() => setWhoIsKnown(true));
  }, [passwordSet]);

  /** After a failed try: where the invitation stands now. */
  const explainFailure = async (failure: unknown): Promise<void> => {
    const tooManyTries = isRefusal(failure) && failure.statusCode === 429;
    const notSet = t(tooManyTries ? 'auth.invite.tooManyTries' : 'auth.invite.notSet');
    answerLost.current = !isRefusal(failure);
    try {
      const next = stepFor(await invitationsClient.verifyInvite({ token: token ?? '' }));
      setStep(next);
      setError(notSet);
      answerLost.current = false;
    } catch {
      setError(answerLost.current ? t('auth.invite.notKnown') : notSet);
    }
    setLoading(false);
  };

  const handleSubmit = async () => {
    if (!isStrongPassword(password)) {
      setError(t('auth.invite.passwordRule'));
      return;
    }
    if (password !== confirmPassword) {
      setError(t('auth.invite.passwordsDiffer'));
      return;
    }

    setLoading(true);
    setError(null);

    // With no answer from the server, whoever is signed in here stays signed in.
    try {
      const next = stepFor(await invitationsClient.verifyInvite({ token: token ?? '' }));
      if (next !== 'form') {
        setStep(next);
        setLoading(false);
        return;
      }
    } catch {
      setError(t(answerLost.current ? 'auth.invite.notKnown' : 'auth.invite.notReached'));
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
        setUnnamedAccount(false);
      }
      await explainFailure(err);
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
    void navigate({ to: '/', replace: true, state: { signInEmail: email, invited: true } });
  };

  const openAsSignedIn = async (): Promise<void> => {
    setLoading(true);
    window.location.replace(await resolveSignInDestination({ redirect: null, returnTo: null }));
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

  if (step === 'notChecked') {
    return (
      <AuthShell
        title={t('auth.invite.notCheckedTitle')}
        subtitle={t('auth.invite.notCheckedBody')}
      >
        <Button
          variant="primary"
          className="auth-submit-button"
          fullWidth
          height={40}
          onClick={checkAgain}
        >
          {t('auth.invite.tryAgain')}
        </Button>
      </AuthShell>
    );
  }

  if (step === 'invalid' || step === 'accepted') {
    const someoneSignedIn = signedInEmail !== '' || unnamedAccount;
    const signInLabel = step === 'invalid' ? 'auth.common.goToSignIn' : 'auth.common.signIn';
    return (
      <AuthShell
        title={t(step === 'invalid' ? 'auth.invite.invalidTitle' : 'auth.invite.acceptedTitle')}
        subtitle={t(step === 'invalid' ? 'auth.invite.invalidBody' : 'auth.invite.acceptedBody')}
      >
        <div className="flex flex-col gap-4">
          {step === 'invalid' && <AuthAlert>{t('auth.invite.askAdmin')}</AuthAlert>}
          {someoneSignedIn && (
            <AuthAlert tone="info">
              <Trans
                t={t}
                i18nKey={
                  signedInEmail ? 'auth.invite.anotherSignsOut' : 'auth.invite.unnamedSignsOut'
                }
                values={{ email: '' }}
                components={{ account: <SetApart text={signedInEmail} /> }}
              />
            </AuthAlert>
          )}
          {signedInEmail && (
            <Button
              variant="primary"
              className="auth-submit-button"
              fullWidth
              height={40}
              loading={loading}
              onClick={() => void openAsSignedIn()}
            >
              <span className="truncate">
                {t('auth.invite.continueAs', { email: signedInEmail })}
              </span>
            </Button>
          )}
          <Button
            variant={signedInEmail ? 'outline' : 'primary'}
            className={signedInEmail ? 'auth-provider-button' : 'auth-submit-button'}
            fullWidth
            height={40}
            loading={!whoIsKnown}
            onClick={openSignIn}
          >
            {t(someoneSignedIn ? 'auth.invite.anotherAccount' : signInLabel)}
          </Button>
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
        subtitle={
          <Trans
            t={t}
            i18nKey={businessName ? 'auth.invite.invitedBy' : 'auth.invite.invitedAs'}
            values={{ business: '', email: '' }}
            components={{
              business: <SetApart text={businessName} />,
              email: <SetApart text={email} />,
            }}
          />
        }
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
                values={{ email: '' }}
                components={{ account: <SetApart text={signedInEmail} /> }}
              />
            </AuthAlert>
          )}

          <AuthPasswordField
            id="invite-password"
            label={t('auth.common.password')}
            placeholder={t('auth.common.atLeastEight')}
            autoComplete="new-password"
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            autoFocus
            required
          />

          <AuthPasswordField
            id="invite-confirm"
            label={t('auth.common.confirmPassword')}
            placeholder={t('auth.common.repeatPassword')}
            autoComplete="new-password"
            value={confirmPassword}
            onChange={(e) => setConfirmPassword(e.target.value)}
            required
          />

          {error && <AuthAlert>{error}</AuthAlert>}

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
