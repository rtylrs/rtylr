// @vitest-environment happy-dom
import React from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, render, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import {
  createMemoryHistory,
  createRootRoute,
  createRoute,
  createRouter,
  RouterProvider,
} from '@tanstack/react-router';
import { installCookieJar } from '../../../../../test/cookieJar';
import { markupLikeText } from '../../../../../test/typedText';
import { initTestI18n } from '../../shared/testing/i18n';
import InviteAccept from './InviteAccept';

const INVITED = 'basma@example.com';
const SIGNED_IN = 'amal@example.com';

let invitation: { valid: boolean; email?: string; business_name?: string };
let signedIn: string;
let removeCookieJar: () => void;

function open(): void {
  const root = createRootRoute();
  const router = createRouter({
    history: createMemoryHistory({ initialEntries: ['/invite/invite-code'] }),
    routeTree: root.addChildren([
      createRoute({ getParentRoute: () => root, path: '/invite/$token', component: InviteAccept }),
    ]),
  });
  render(
    <QueryClientProvider client={new QueryClient()}>
      {/* The test router is not the app's registered one. */}
      <RouterProvider router={router as never} />
    </QueryClientProvider>
  );
}

/** The sentence with these words, and the values set apart in it. */
async function expectSentence(words: string, values: string[]): Promise<void> {
  await waitFor(() => {
    const sentence = [...document.querySelectorAll('*')]
      .filter((element) => element.textContent === words)
      .pop();
    expect(sentence, `no sentence reads: ${words}`).toBeDefined();
    expect(
      [...sentence!.querySelectorAll('*')].map((el) => [el.tagName, el.textContent, el.className])
    ).toEqual(values.map((value) => ['BDI', value, 'font-medium text-[#111]']));
  });
}

beforeEach(() => {
  removeCookieJar = installCookieJar();
  signedIn = '';
  invitation = { valid: true, email: INVITED, business_name: 'Acme' };
  vi.stubGlobal('fetch', async (input: RequestInfo | URL) => {
    const { pathname } = new URL(String(input));
    if (pathname.endsWith('/invitations/verify')) return Response.json(invitation);
    if (pathname.endsWith('/users/me')) return Response.json({ id: '1', email: signedIn });
    throw new Error(`unexpected request to ${pathname}`);
  });
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  removeCookieJar();
});

const COPY = {
  en: {
    invitedBy: (business: string, email: string) =>
      `${business} invited you to join their team on rtylr as ${email}.`,
    invitedAs: (email: string) => `You have been invited to join a team on rtylr as ${email}.`,
    signedInAs: (email: string) =>
      `${email} is signed in on this browser. Setting your password signs that account out here.`,
    anotherSignsOut: (email: string) => `Signing in with another account signs ${email} out here.`,
  },
  ar: {
    invitedBy: (business: string, email: string) =>
      `دعاك ${business} إلى الانضمام إلى فريقه على rtylr بالبريد ${email}.`,
    invitedAs: (email: string) => `تمت دعوتك إلى الانضمام إلى فريق على rtylr بالبريد ${email}.`,
    signedInAs: (email: string) =>
      `الحساب ${email} مسجّل الدخول على هذا المتصفح. عند تعيين كلمة مرورك سيتم تسجيل خروج هذا الحساب من هنا.`,
    anotherSignsOut: (email: string) => `تسجيل الدخول بحساب آخر يُخرج ${email} من هنا.`,
  },
  fr: {
    invitedBy: (business: string, email: string) =>
      `${business} vous invite à rejoindre son équipe sur rtylr avec l'adresse ${email}.`,
    invitedAs: (email: string) =>
      `Vous êtes invité à rejoindre une équipe sur rtylr avec l'adresse ${email}.`,
    signedInAs: (email: string) =>
      `${email} est connecté sur ce navigateur. Définir votre mot de passe déconnectera ce compte ici.`,
    anotherSignsOut: (email: string) =>
      `Se connecter avec un autre compte déconnecte ${email} ici.`,
  },
};

describe.each(['en', 'ar', 'fr'] as const)(
  'text typed by people on an invitation, in %s',
  (lang) => {
    const copy = COPY[lang];

    beforeEach(() => initTestI18n(lang));

    it.each(['Acme', ...markupLikeText('name', 'email')])(
      'shows the business name %s as typed',
      async (text) => {
        invitation.business_name = text;
        open();
        await expectSentence(copy.invitedBy(text, INVITED), [text, INVITED]);
      }
    );

    it.each(markupLikeText('name', 'business'))(
      'shows the invited email %s as typed',
      async (text) => {
        invitation.email = text;
        open();
        await expectSentence(copy.invitedBy('Acme', text), ['Acme', text]);
      }
    );

    it.each([INVITED, ...markupLikeText('name', 'email')])(
      'shows the email %s as typed when the business has no name',
      async (text) => {
        invitation = { valid: true, email: text };
        open();
        await expectSentence(copy.invitedAs(text), [text]);
      }
    );

    it.each([SIGNED_IN, ...markupLikeText('account', 'email')])(
      'shows the signed-in account %s as typed on the password form',
      async (text) => {
        document.cookie = 'token=a.b.c; path=/';
        signedIn = text;
        open();
        await expectSentence(copy.signedInAs(text), [text]);
      }
    );

    it.each([SIGNED_IN, ...markupLikeText('account', 'email')])(
      'shows the signed-in account %s as typed on a spent link',
      async (text) => {
        document.cookie = 'token=a.b.c; path=/';
        signedIn = text;
        invitation = { valid: false };
        open();
        await expectSentence(copy.anotherSignsOut(text), [text]);
      }
    );
  }
);
