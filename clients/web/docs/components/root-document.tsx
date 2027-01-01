import type { Metadata } from 'next';
import { IBM_Plex_Sans_Arabic } from 'next/font/google';
import type { ReactNode } from 'react';
import '../app/globals.css';
import { getSearchEntries } from '../lib/content';
import { directionOf, type DocLanguage } from '../lib/languages';
import { strings } from '../lib/strings';
import { getNavGroups } from './navigation-data';
import { SiteFooter } from './site-footer';
import { SiteHeader } from './site-header';

// The site font has no Arabic letters. No preload: this file also renders English and French.
const arabicFont = IBM_Plex_Sans_Arabic({
  subsets: ['arabic'],
  weight: ['400', '500', '700'],
  variable: '--font-arabic',
  preload: false,
});

export function rootMetadata(language: DocLanguage): Metadata {
  const { siteTitle, siteDescription } = strings(language);
  return {
    metadataBase: new URL('https://docs.rtylr.com'),
    title: { default: siteTitle, template: `%s · ${siteTitle}` },
    description: siteDescription,
    icons: {
      icon: [
        { url: '/favicon.ico' },
        { url: '/favicon/favicon-32x32.png', sizes: '32x32', type: 'image/png' },
        { url: '/favicon/favicon-16x16.png', sizes: '16x16', type: 'image/png' },
      ],
      apple: [{ url: '/favicon/apple-touch-icon.png', sizes: '180x180', type: 'image/png' }],
    },
  };
}

type RootDocumentProps = {
  language: DocLanguage;
  children: ReactNode;
};

export function RootDocument({ language, children }: RootDocumentProps) {
  return (
    <html
      lang={language}
      dir={directionOf(language)}
      className={language === 'ar' ? arabicFont.variable : undefined}
    >
      <head>
        <link rel="stylesheet" href="https://cdn.overbuilt.sh/fonts/v1/font.css?rev=1.010" />
      </head>
      <body>
        <SiteHeader
          language={language}
          navGroups={getNavGroups(language)}
          searchEntries={getSearchEntries(language)}
        />
        {children}
        <SiteFooter language={language} />
      </body>
    </html>
  );
}
