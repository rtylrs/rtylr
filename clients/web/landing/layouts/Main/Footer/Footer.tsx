import Link from 'next/link';
import { useRouter } from 'next/router';
import { ASSETS, APP_URLS, resolveAuthUrl } from '@voxire/config';
import { ManageConsentLink } from '@voxire/consent';
import React from 'react';
import { motion } from 'motion/react';
import { useTranslation } from 'react-i18next';
import { cn } from '../../../lib/cn';
import { fadeInUp, staggerContainer, viewportOnce } from '../../../lib/animations';
import { navigateExternal } from '../../../lib/navigation';
import {
  basePathOf,
  isLocalisedRoute,
  localeFromPath,
  localisePath,
  navPath,
  shippedLocales,
} from '../../../lib/locales';
import { track, EV_SIGNUP_CLICK, EV_CTA_CLICK } from '../../../lib/analytics';
import { INDUSTRY_IDS, PRODUCT_IDS, SOLUTIONS } from '../../../lib/solutions';
import styles from './Footer.module.scss';

const Footer: React.FC = () => {
  const router = useRouter();
  // First t() call sites in this repo. The provider has been mounted in
  // _app.tsx since the site launched and nothing consumed it.
  const { t } = useTranslation();
  const isDemoPage = router.pathname === '/demo';
  // The legal/trust links point at real routes in this locale now, not just
  // a translated label over an English-only destination.
  const locale = localeFromPath(router.asPath).code;
  // The header's language menu only renders its links once it is opened, so
  // a crawler reading the served HTML never sees them. These are the same
  // links as plain anchors: this page in each other shipped language, or
  // that language's home page when this page has no translation.
  const base = basePathOf(router.asPath.split(/[?#]/)[0]);
  const otherLanguages = shippedLocales()
    .filter((l) => l.code !== locale)
    .map((l) => ({
      code: l.code,
      htmlLang: l.htmlLang,
      endonym: l.endonym,
      href: localisePath(isLocalisedRoute(base) ? base : '/', l.code),
    }));

  const handleSignupClick = () => {
    track(EV_SIGNUP_CLICK, { source: 'footer' });
    navigateExternal(`${resolveAuthUrl()}/register`);
  };

  const handleBookDemoClick = () => {
    track(EV_CTA_CLICK, { cta: 'demo', page: router.pathname });
    router.push('/demo');
  };

  const footerSections = [
    {
      id: 'product',
      title: t('footer.group.product'),
      links: [
        { to: navPath('/workspace/', locale), label: t('footer.link.workspace') },
        ...PRODUCT_IDS.map((id) => ({
          to: navPath(SOLUTIONS[id].path, locale),
          label: t(`pages.${id}.meta.name`),
        })),
        { to: navPath('/pricing', locale), label: t('footer.link.pricing') },
        { to: '/hardware', label: t('footer.link.hardware') },
      ],
    },
    {
      id: 'solutions',
      title: t('footer.group.solutions'),
      links: INDUSTRY_IDS.map((id) => ({
        to: navPath(SOLUTIONS[id].path, locale),
        label: t(`pages.${id}.meta.name`),
      })),
    },
    {
      id: 'resources',
      title: t('footer.group.resources'),
      links: [
        { to: navPath('/blog', locale), label: t('footer.link.blog') },
        {
          to: 'https://docs.rtylr.com',
          label: t('footer.link.documentation'),
          external: true,
        },
        { to: '/integrations', label: t('footer.link.integrations') },
        { to: '/support', label: t('footer.link.helpCenter') },
      ],
    },
    {
      id: 'developers',
      title: t('footer.group.developers'),
      links: [
        {
          to: 'https://docs.rtylr.com',
          label: t('footer.link.documentation'),
          external: true,
        },
        { to: 'https://status.rtylr.com', label: t('footer.link.status'), external: true },
      ],
    },
    {
      id: 'company',
      title: t('footer.group.company'),
      links: [
        { to: navPath('/about/', locale), label: t('footer.link.about') },
        { to: 'https://voxire.com/careers', label: t('footer.link.careers'), external: true },
        { to: '/partners', label: t('footer.link.partners') },
        { to: navPath('/contact', locale), label: t('footer.link.contact') },
      ],
    },
  ];

  const socialLinks: Array<{
    href: string;
    icon: React.ComponentType;
    label: string;
  }> = [];

  return (
    <footer className={styles.footer} role="contentinfo">
      <motion.div
        className={styles['footer-container']}
        initial="hidden"
        whileInView="visible"
        viewport={viewportOnce}
        variants={staggerContainer}
      >
        <div className={styles['footer-top']}>
          <motion.div className={styles['footer-logo-section']} variants={fadeInUp}>
            <img
              src={ASSETS.logos.light}
              alt={t('footer.logoAlt')}
              className={styles['footer-logo']}
              loading="lazy"
              decoding="async"
            />
          </motion.div>

          <div className={styles['footer-nav']}>
            {footerSections.map((section) => (
              <motion.div key={section.id} className={styles['footer-section']} variants={fadeInUp}>
                {/*
                  A <p>, not an <h3>. These are labels for groups of links,
                  not sections of the document, and as headings they broke
                  the outline on every page whose main content has no <h2>:
                  /demo/ and /404/ went h1 straight to h3 purely because of
                  the footer. The nav below already carries the accessible
                  name via aria-label, so nothing is lost by demoting this.
                */}
                <p className={styles['footer-section-title']}>{section.title}</p>
                <nav aria-label={t('footer.navLabel', { group: section.title })}>
                  <ul className={styles['footer-links']}>
                    {section.links.map((link) => (
                      <li key={link.to}>
                        {link.external ? (
                          <a
                            href={link.to}
                            target="_blank"
                            rel="noopener noreferrer"
                            className={styles['footer-link']}
                          >
                            {link.label}
                          </a>
                        ) : (
                          <Link href={link.to} className={styles['footer-link']}>
                            {link.label}
                          </Link>
                        )}
                      </li>
                    ))}
                  </ul>
                </nav>
              </motion.div>
            ))}
          </div>

          <motion.div className={styles['footer-cta']} variants={fadeInUp}>
            {/* Fill comes from the global button rule: solid ink, and the
                outline variant for the class containing "secondary". */}
            <button type="button" onClick={handleSignupClick} className={styles['cta-button']}>
              {t('common.cta.getStarted')}
            </button>
            {!isDemoPage && (
              <button
                type="button"
                onClick={handleBookDemoClick}
                className={cn(styles['cta-button'], styles['cta-secondary'])}
              >
                {t('common.cta.bookDemo')}
              </button>
            )}
          </motion.div>
        </div>

        <motion.div className={styles['footer-bottom']} variants={fadeInUp}>
          <div className={styles['footer-legal']}>
            <Link href={navPath('/legal/terms/', locale)} className={styles['legal-link']}>
              {t('footer.legal.terms')}
            </Link>
            <Link
              href={navPath('/legal/privacy-policy/', locale)}
              className={styles['legal-link']}
            >
              {t('footer.legal.privacy')}
            </Link>
            <Link href={navPath('/legal/security/', locale)} className={styles['legal-link']}>
              {t('footer.legal.security')}
            </Link>
            <Link href={navPath('/trust/', locale)} className={styles['legal-link']}>
              {t('footer.legal.trust')}
            </Link>
            <ManageConsentLink className={styles['legal-link']}>
              {t('footer.legal.cookies')}
            </ManageConsentLink>
            <a
              href="https://voxire.com"
              target="_blank"
              rel="noopener noreferrer"
              className={styles['legal-link']}
            >
              {t('footer.legal.parent')}
            </a>
            {otherLanguages.map((l) => (
              <Link
                key={l.code}
                href={l.href}
                lang={l.htmlLang}
                hrefLang={l.htmlLang}
                className={styles['legal-link']}
              >
                {l.endonym}
              </Link>
            ))}
          </div>
          <p className={styles.copyright}>© RTYLR {new Date().getFullYear()}</p>
        </motion.div>
      </motion.div>
    </footer>
  );
};

export default Footer;
