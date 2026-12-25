import React, { useMemo, useState } from 'react';
import { cn } from '../../lib/cn';
import { motion } from 'motion/react';
import { useTranslation } from 'react-i18next';
import { useRouter } from 'next/router';
import {
  CreditCard,
  Truck,
  Mail,
  Calendar,
  BookOpen,
  Globe,
  Printer,
  Link as LinkIcon,
  Search,
} from 'lucide-react';
import AppLayout from '../../components/Layout/AppLayout';
import MainLayout from '../../layouts/Main/MainLayout';
import HelmetContainer from '../../components/HelmetContainer';
import { itemListSchema } from '../../lib/structured-data';
import { APP_URLS } from '@voxire/config';
import { navigateExternal } from '../../lib/navigation';
import { blurFadeIn, staggerBlur, viewportOnce } from '../../lib/animations';
import Lines from '../../components/text/Lines';
import styles from './integrations.module.scss';

// ── Integration catalog ───────────────────────────────────────────────────
// What the product connects to today, read from the app and the API, not
// from a roadmap. An entry is `live` when it works for a customer now,
// `export` when it is a file the customer downloads, and `none` when it is
// not connected. The `none` entries are here on purpose: a reader asking
// whether rtylr works with a card terminal deserves the answer on the page.
// Names and summaries live in integrations.items.<key>.
type Category = 'Payments' | 'Accounting' | 'Delivery' | 'Comms' | 'Hardware' | 'Productivity';
type Status = 'live' | 'export' | 'none';

interface Integration {
  key: string;
  category: Category;
  status: Status;
}

const INTEGRATIONS: Integration[] = [
  { key: 'email', category: 'Comms', status: 'live' },
  { key: 'webPush', category: 'Comms', status: 'live' },
  { key: 'receiptPrinters', category: 'Hardware', status: 'live' },
  { key: 'cashDrawer', category: 'Hardware', status: 'live' },
  { key: 'kitchenDisplay', category: 'Hardware', status: 'live' },
  { key: 'googleSignIn', category: 'Productivity', status: 'live' },
  { key: 'github', category: 'Productivity', status: 'live' },
  { key: 'csv', category: 'Productivity', status: 'live' },
  { key: 'webhooks', category: 'Productivity', status: 'live' },
  { key: 'quickbooks', category: 'Accounting', status: 'export' },
  { key: 'xero', category: 'Accounting', status: 'export' },
  { key: 'reportsCsv', category: 'Accounting', status: 'export' },
  { key: 'cardTerminals', category: 'Payments', status: 'none' },
  { key: 'paymentGateways', category: 'Payments', status: 'none' },
  { key: 'deliveryApps', category: 'Delivery', status: 'none' },
  { key: 'sms', category: 'Comms', status: 'none' },
  { key: 'workTools', category: 'Productivity', status: 'none' },
];

const STATUS_CLASS: Record<Status, string> = {
  live: styles.status_live,
  export: styles.status_beta,
  none: styles.status_soon,
};

// The headers that sign a delivery, how to check them, and the events a
// registered webhook receives today. Identifiers, not copy. The format is
// sign() in services/onion/contexts/webhooks/src/sender.rs.
const WEBHOOK_SAMPLE = [
  'X-Rtylr-Event: order_created',
  'X-Rtylr-Signature:',
  '  t=<timestamp>,v1=<hex>',
  '',
  'v1 = HMAC-SHA256(secret,',
  '  "<timestamp>.<raw body>")',
  '',
  'order_created',
  'menu.order.created',
  'menu.profile.published',
  'menu.table.action_requested',
  'menu.loyalty.stamp_earned',
].join('\n');

const CATEGORIES: {
  id: Category | 'all';
  key: string;
  icon: React.FC<React.SVGProps<SVGSVGElement>>;
}[] = [
  // The id is the filter value and matches Category; the
  // visible label comes from integrations.categories.<key>.
  { id: 'all', key: 'all', icon: Globe },
  { id: 'Payments', key: 'payments', icon: CreditCard },
  { id: 'Accounting', key: 'accounting', icon: BookOpen },
  { id: 'Delivery', key: 'delivery', icon: Truck },
  { id: 'Comms', key: 'comms', icon: Mail },
  { id: 'Hardware', key: 'hardware', icon: Printer },
  { id: 'Productivity', key: 'productivity', icon: Calendar },
];

const IntegrationsPage = (): React.JSX.Element => {
  const { t } = useTranslation();
  const router = useRouter();
  const [query, setQuery] = useState('');
  const [activeCategory, setActiveCategory] = useState<(typeof CATEGORIES)[number]['id']>('all');

  const catalogue = useMemo(
    () =>
      INTEGRATIONS.map((i) => ({
        ...i,
        name: t(`integrations.items.${i.key}.name`),
        summary: t(`integrations.items.${i.key}.summary`),
        categoryLabel: t(
          `integrations.categories.${CATEGORIES.find((c) => c.id === i.category)?.key ?? 'all'}`
        ),
      })),
    [t]
  );

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return catalogue.filter((i) => {
      if (activeCategory !== 'all' && i.category !== activeCategory) return false;
      if (!q) return true;
      return (
        i.name.toLowerCase().includes(q) ||
        i.summary.toLowerCase().includes(q) ||
        i.categoryLabel.toLowerCase().includes(q)
      );
    });
  }, [catalogue, query, activeCategory]);

  const goRegister = (): void => {
    navigateExternal(`${APP_URLS.auth}/register`);
  };

  const goContact = (): void => {
    void router.push('/contact');
  };

  return (
    <AppLayout>
      <MainLayout>
        <HelmetContainer
          title={t('integrations.meta.title')}
          description={t('integrations.meta.description')}
          canonical="https://rtylr.com/integrations/"
          structuredData={itemListSchema({
            name: 'Integrations',
            path: '/integrations/',
            description: t('integrations.meta.description'),
            // Generated from the array the page renders, so the list in
            // the markup and the list on screen cannot drift apart. Only
            // what is connected: a list of integrations must not name the
            // ones that do not exist.
            items: catalogue.filter((i) => i.status !== 'none').map((i) => i.name),
          })}
        />

        <div className={styles.page}>
          {/* HERO */}
          <section className={styles.hero}>
            <motion.div
              className={styles.heroInner}
              initial="hidden"
              animate="visible"
              variants={staggerBlur}
            >
              <motion.span className={styles.heroEyebrow} variants={blurFadeIn}>
                <LinkIcon size={13} strokeWidth={2} />
                {t('integrations.hero.eyebrow')}
              </motion.span>
              <motion.h1 className={styles.heroTitle} variants={blurFadeIn}>
                <Lines text={t('integrations.hero.title')} />
              </motion.h1>
              <motion.p className={styles.heroSubtitle} variants={blurFadeIn}>
                {t('integrations.hero.subtitle')}
              </motion.p>

              <motion.div className={styles.searchRow} variants={blurFadeIn}>
                <div className={styles.searchBox}>
                  <Search size={16} strokeWidth={2} className={styles.searchIcon} />
                  <input
                    type="search"
                    placeholder={t('integrations.hero.searchPlaceholder')}
                    value={query}
                    onChange={(e) => setQuery(e.target.value)}
                    className={styles.searchInput}
                  />
                </div>
              </motion.div>

              <motion.div className={styles.categoryTabs} variants={blurFadeIn}>
                {CATEGORIES.map(({ id, key, icon: Icon }) => (
                  <button
                    key={id}
                    type="button"
                    className={cn(
                      styles.categoryTab,
                      activeCategory === id && styles.categoryTabActive
                    )}
                    onClick={() => setActiveCategory(id)}
                  >
                    <Icon width={14} height={14} strokeWidth={1.8} />
                    {t(`integrations.categories.${key}`)}
                  </button>
                ))}
              </motion.div>
            </motion.div>
          </section>

          {/* GRID */}
          <section className={styles.gridSection}>
            <motion.div
              className={styles.grid}
              initial="hidden"
              whileInView="visible"
              viewport={viewportOnce}
              variants={staggerBlur}
              key={`${activeCategory}-${query}`}
            >
              {filtered.length === 0 ? (
                <div className={styles.empty}>
                  {t('integrations.empty')}{' '}
                  <a href="mailto:support@voxire.com">support@voxire.com</a>
                </div>
              ) : (
                filtered.map((integration) => (
                  <motion.div
                    key={integration.key}
                    className={styles.card}
                    variants={blurFadeIn}
                    whileHover={{ y: -3 }}
                  >
                    <div className={styles.cardHeader}>
                      <div className={styles.cardLogo}>
                        {integration.name
                          .split(' ')
                          .map((w) => w[0])
                          .slice(0, 2)
                          .join('')}
                      </div>
                      <span
                        className={cn(styles.statusPill, STATUS_CLASS[integration.status])}
                      >
                        {t(`integrations.status.${integration.status}`)}
                      </span>
                    </div>
                    <div className={styles.cardName}>{integration.name}</div>
                    <div className={styles.cardCategory}>{integration.categoryLabel}</div>
                    <p className={styles.cardSummary}>{integration.summary}</p>
                  </motion.div>
                ))
              )}
            </motion.div>
          </section>

          {/* API CTA */}
          <motion.section
            className={styles.apiSection}
            initial="hidden"
            whileInView="visible"
            viewport={viewportOnce}
            variants={staggerBlur}
          >
            <motion.div className={styles.apiInner} variants={blurFadeIn}>
              <div className={styles.apiSide}>
                <span className={styles.sectionEyebrow}>{t('integrations.api.eyebrow')}</span>
                <h2 className={styles.apiTitle}>{t('integrations.api.title')}</h2>
                <p className={styles.apiCopy}>
                  {t('integrations.api.copy')}
                </p>
                <div className={styles.apiLinks}>
                  <a
                    href="https://docs.rtylr.com"
                    target="_blank"
                    rel="noopener noreferrer"
                    className={styles.apiPrimary}
                  >
                    {t('integrations.api.docs')}
                  </a>
                  <button type="button" onClick={goContact} className={styles.apiSecondary}>
                    {t('integrations.api.contact')}
                  </button>
                </div>
              </div>
              <div className={styles.apiSample} aria-hidden="true">
                <div className={styles.apiSampleHead}>
                  <span className={styles.apiSampleMethod}>POST</span>
                  <span className={styles.apiSampleUrl}>{t('integrations.api.sampleTarget')}</span>
                </div>
                <pre className={styles.apiSampleBody}>{WEBHOOK_SAMPLE}</pre>
              </div>
            </motion.div>
          </motion.section>

          {/* BOTTOM CTA */}
          <motion.section
            className={styles.ctaBlock}
            initial="hidden"
            whileInView="visible"
            viewport={viewportOnce}
            variants={staggerBlur}
          >
            <motion.h2 className={styles.ctaTitle} variants={blurFadeIn}>
              <Lines text={t('integrations.cta.title')} />
            </motion.h2>
            <motion.div className={styles.ctaButtons} variants={blurFadeIn}>
              <button type="button" onClick={goRegister} className={styles.ctaPrimary}>
                {t('integrations.cta.primary')}
              </button>
              <button type="button" onClick={goContact} className={styles.ctaSecondary}>
                {t('integrations.cta.secondary')}
              </button>
            </motion.div>
          </motion.section>
        </div>
      </MainLayout>
    </AppLayout>
  );
};

export default IntegrationsPage;
