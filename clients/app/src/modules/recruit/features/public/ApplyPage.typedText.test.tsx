import React from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import {
  createMemoryHistory,
  createRootRoute,
  createRoute,
  createRouter,
  RouterProvider,
} from '@tanstack/react-router';
import { markupLikeText } from '../../../../../test/typedText';
import { initTestI18n } from '../../shared/testing/i18n';
import type { Customization, RecruitCareer } from '../../shared/lib/types';
import ApplyPage from './ApplyPage';

const PRIVACY = 'https://acme.test/privacy';
const TERMS = 'https://acme.test/terms';

let title: string;
let brandName: string;
let links: Pick<Customization, 'privacyUrl' | 'termsUrl'>;

vi.mock('../../shared/hooks/queries/usePublic', () => ({
  usePublicCareer: () => ({
    data: {
      career: { id: 7, slug: 'barista', title } as RecruitCareer,
      customization: { slug: 'acme', brandName, requireConsent: true, ...links } as Customization,
      fields: [],
    },
    isLoading: false,
    error: null,
  }),
  useSubmitApplication: () => ({
    mutate: (_body: unknown, options: { onSuccess: () => void }) => options.onSuccess(),
    isPending: false,
  }),
  uploadResume: vi.fn(),
}));

vi.mock('sonner', () => ({ toast: { success: vi.fn(), error: vi.fn() } }));

async function openForm(): Promise<void> {
  const root = createRootRoute();
  const router = createRouter({
    history: createMemoryHistory({ initialEntries: ['/acme/barista/apply'] }),
    routeTree: root.addChildren([
      createRoute({
        getParentRoute: () => root,
        path: '/$slug/$careerSlug/apply',
        component: ApplyPage,
      }),
    ]),
  });
  await router.load();
  await act(async () => {
    // The test router is not the app's registered one.
    render(<RouterProvider router={router as never} />);
  });
}

const consentSentence = (): HTMLElement =>
  screen.getByRole('checkbox').parentElement!.querySelector('span')!;

async function thanksSentence(): Promise<HTMLElement> {
  await openForm();
  fireEvent.click(screen.getByRole('checkbox'));
  const [name, email] = screen.getAllByRole('textbox');
  fireEvent.change(name, { target: { value: 'Jamie Doe' } });
  fireEvent.change(email, { target: { value: 'jamie@example.com' } });
  await act(async () => {
    fireEvent.submit(name.closest('form')!);
  });
  return screen.getByRole('heading', { level: 1 }).nextElementSibling as HTMLElement;
}

const parts = (sentence: HTMLElement) =>
  [...sentence.querySelectorAll('*')].map((el) => [
    el.tagName,
    el.textContent,
    el.getAttribute('href') ?? el.className,
  ]);

const COPY = {
  en: {
    thanks: (role: string, brand: string) =>
      `Thanks for applying to ${role}. The ${brand} team will review and reach out if there's a fit.`,
    consent: (brand: string) => `I agree to ${brand}'s processing of my application data.`,
    seePrivacy: ' See the privacy policy.',
    seeTerms: ' See the terms.',
    seeBoth: ' See the privacy policy and terms.',
    privacy: 'privacy policy',
    terms: 'terms',
  },
  ar: {
    thanks: (role: string, brand: string) =>
      `شكرًا لتقديمك على ${role}. سيراجع فريق ${brand} طلبك ويتواصل معك إن كان هناك تطابق.`,
    consent: (brand: string) => `أوافق على معالجة ${brand} لبيانات طلبي.`,
    seePrivacy: ' اطّلع على سياسة الخصوصية.',
    seeTerms: ' اطّلع على الشروط.',
    seeBoth: ' اطّلع على سياسة الخصوصية والشروط.',
    privacy: 'سياسة الخصوصية',
    terms: 'الشروط',
  },
  fr: {
    thanks: (role: string, brand: string) =>
      `Merci d'avoir postulé à ${role}. L'équipe ${brand} examinera votre candidature et vous répondra si votre profil correspond.`,
    consent: (brand: string) =>
      `J'accepte le traitement des données de ma candidature par ${brand}.`,
    seePrivacy: ' Consultez la politique de confidentialité.',
    seeTerms: ' Consultez les conditions.',
    seeBoth: ' Consultez la politique de confidentialité et les conditions.',
    privacy: 'politique de confidentialité',
    terms: 'conditions',
  },
};

afterEach(cleanup);

describe.each(['en', 'ar', 'fr'] as const)('text typed by the business, in %s', (lang) => {
  const copy = COPY[lang];

  beforeEach(async () => {
    await initTestI18n(lang);
    title = 'Barista';
    brandName = 'Acme';
    links = { privacyUrl: PRIVACY, termsUrl: TERMS };
  });

  it.each(['Barista', ...markupLikeText('name', 'brand')])(
    'thanks for the role %s as typed',
    async (text) => {
      title = text;
      const sentence = await thanksSentence();
      expect(sentence.textContent).toBe(copy.thanks(text, 'Acme'));
      expect(parts(sentence)).toEqual([
        ['BDI', text, 'font-medium'],
        ['BDI', 'Acme', ''],
      ]);
    }
  );

  it.each(markupLikeText('name', 'title'))('thanks from the brand %s as typed', async (text) => {
    brandName = text;
    const sentence = await thanksSentence();
    expect(sentence.textContent).toBe(copy.thanks('Barista', text));
    expect(parts(sentence)).toEqual([
      ['BDI', 'Barista', 'font-medium'],
      ['BDI', text, ''],
    ]);
  });

  it.each(['Acme', ...markupLikeText('privacy', 'brand'), ...markupLikeText('terms', 'brand')])(
    'asks consent for the brand %s as typed',
    async (text) => {
      brandName = text;
      await openForm();
      expect(consentSentence().textContent).toBe(copy.consent(text) + copy.seeBoth);
      expect(parts(consentSentence())).toEqual([
        ['BDI', text, ''],
        ['A', copy.privacy, PRIVACY],
        ['A', copy.terms, TERMS],
      ]);
    }
  );

  it.each([
    ['no link', '', '', ''],
    ['the privacy link', PRIVACY, '', copy.seePrivacy],
    ['the terms link', '', TERMS, copy.seeTerms],
  ])('asks consent with %s', async (_name, privacyUrl, termsUrl, see) => {
    const [text] = markupLikeText('privacy', 'brand');
    brandName = text;
    links = { privacyUrl, termsUrl };
    await openForm();
    expect(consentSentence().textContent).toBe(copy.consent(text) + see);
    expect(parts(consentSentence()).map(([, , href]) => href)).toEqual([
      '',
      ...[privacyUrl, termsUrl].filter(Boolean),
    ]);
  });
});
