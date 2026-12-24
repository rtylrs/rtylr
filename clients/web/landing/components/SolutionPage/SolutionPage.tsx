import React, { useRef } from 'react';
import Link from 'next/link';
import { motion, useInView } from 'motion/react';
import { useTranslation } from 'react-i18next';
import { useRouter } from 'next/router';
import { APP_URLS } from '@voxire/config';

import AppLayout from '../Layout/AppLayout';
import MainLayout from '../../layouts/Main/MainLayout';
import HelmetContainer from '../HelmetContainer';
import DirectAnswer from '../DirectAnswer/DirectAnswer';
import FaqSection from '../FaqSection/FaqSection';
import CTASection from '../home/CTASection/CTASection';
import { SplitWords } from '../motion/SplitWords';
import { useFaq } from '../../lib/faqs';
import { productWithBreadcrumbs, webPageSchema } from '../../lib/structured-data';
import { localeFromPath, navPath } from '../../lib/locales';
import { navigateExternal } from '../../lib/navigation';
import { blurFadeIn, staggerBlur, viewportOnce } from '../../lib/animations';
import { track, EV_CTA_CLICK, EV_SIGNUP_CLICK } from '../../lib/analytics';
import { SOLUTIONS, type SolutionId } from '../../lib/solutions';
import { SOLUTION_DEMOS } from './demos';
import styles from './SolutionPage.module.scss';

interface TitledItem {
  title: string;
  body: string;
}

/**
 * One product page or one business-type page.
 *
 * The six module pages this replaces were each a bespoke 400 to 700 line
 * component with its own 800 line stylesheet, and they were merged into
 * /workspace/ partly because keeping six copies true was more work than
 * anyone did. A single page cannot rank for "POS system" and "payroll
 * software" at once, so the pages are back, but as one template fed by
 * `lib/solutions.ts` and the `pages.<id>` locale keys. Adding a page is a
 * registry entry, a thin route file and its copy.
 *
 * Every page has the same spine, in the order a buyer and an extractor
 * both read it: what it is (the direct answer), what it does, how it
 * connects to the rest, what it does not do yet, then questions. The
 * "does not do yet" block is not modesty. The product is in beta, and a
 * page that lists its limits is the one a careful reader believes.
 */
const SolutionPage = ({ id }: { id: SolutionId }): React.JSX.Element => {
  const { t } = useTranslation();
  const router = useRouter();
  const faq = useFaq(id);
  const solution = SOLUTIONS[id];
  const locale = localeFromPath(router.asPath).code;
  const Demo = SOLUTION_DEMOS[id];
  const stageRef = useRef<HTMLDivElement>(null);
  const inView = useInView(stageRef, { margin: '-15% 0px' });

  const list = (key: string): TitledItem[] =>
    t(`pages.${id}.${key}`, { returnObjects: true }) as unknown as TitledItem[];
  const limits = t(`pages.${id}.limits.items`, { returnObjects: true }) as unknown as string[];

  const goRegister = (): void => {
    track(EV_SIGNUP_CLICK, { source: `${id}-hero` });
    navigateExternal(`${APP_URLS.auth}/register`);
  };

  const goDemo = (): void => {
    track(EV_CTA_CLICK, { cta: 'demo', page: router.pathname });
    void router.push('/demo');
  };

  const name = t(`pages.${id}.meta.name`);
  const description = t(`pages.${id}.meta.description`);
  const structuredData =
    solution.kind === 'product'
      ? productWithBreadcrumbs({
          name,
          path: solution.path,
          subCategory: solution.subCategory,
          description: t(`pages.${id}.meta.schemaDescription`),
        })
      : webPageSchema({
          name,
          path: solution.path,
          description: t(`pages.${id}.meta.schemaDescription`),
        });

  return (
    <AppLayout>
      <MainLayout>
        <HelmetContainer
          title={t(`pages.${id}.meta.title`)}
          description={description}
          canonical={`https://rtylr.com${solution.path}`}
          structuredData={structuredData}
        />

        <div className={styles.page} style={{ '--area': solution.color } as React.CSSProperties}>
          <header className={styles.hero}>
            <motion.div initial="hidden" animate="visible" variants={staggerBlur}>
              <motion.span className={styles.eyebrow} variants={blurFadeIn}>
                <span className={styles.dot} />
                {t(`pages.${id}.hero.eyebrow`)}
              </motion.span>
              <SplitWords
                as="h1"
                className={styles.heroTitle}
                text={t(`pages.${id}.hero.title`)}
                restLinesClassName={styles.muted}
                delay={0.1}
              />
              <motion.p className={styles.heroSubtitle} variants={blurFadeIn}>
                {t(`pages.${id}.hero.subtitle`)}
              </motion.p>
              <motion.div className={styles.heroCtas} variants={blurFadeIn}>
                <button type="button" onClick={goRegister} className={styles.ctaPrimary}>
                  {t('common.cta.getStarted')}
                </button>
                <button type="button" onClick={goDemo} className={styles.ctaSecondary}>
                  {t('common.cta.bookDemo')}
                </button>
              </motion.div>
            </motion.div>
          </header>

          <DirectAnswer label={t(`pages.${id}.answer.label`)}>
            {t(`pages.${id}.answer.body`)}
          </DirectAnswer>

          <section className={styles.section}>
            <div className={styles.split}>
              <motion.div
                initial="hidden"
                whileInView="visible"
                viewport={viewportOnce}
                variants={staggerBlur}
              >
                <motion.h2 className={styles.sectionTitle} variants={blurFadeIn}>
                  {t(`pages.${id}.capabilities.title`)}
                </motion.h2>
                <motion.ul className={styles.items} variants={blurFadeIn}>
                  {list('capabilities.items').map((item) => (
                    <li key={item.title} className={styles.item}>
                      <h3 className={styles.itemTitle}>{item.title}</h3>
                      <p className={styles.itemBody}>{item.body}</p>
                    </li>
                  ))}
                </motion.ul>
              </motion.div>
              <div className={styles.stage} ref={stageRef} aria-hidden="true">
                <div className={styles.demo}>
                  <Demo isActive={inView} />
                </div>
              </div>
            </div>
          </section>

          <section className={styles.section}>
            <div className={styles.narrow}>
              <h2 className={styles.sectionTitle}>{t(`pages.${id}.connects.title`)}</h2>
              <p className={styles.sectionIntro}>{t(`pages.${id}.connects.intro`)}</p>
              <ul className={styles.items}>
                {list('connects.items').map((item) => (
                  <li key={item.title} className={styles.item}>
                    <h3 className={styles.itemTitle}>{item.title}</h3>
                    <p className={styles.itemBody}>{item.body}</p>
                  </li>
                ))}
              </ul>
            </div>
          </section>

          <section className={styles.section}>
            <div className={styles.narrow}>
              <h2 className={styles.sectionTitle}>{t(`pages.${id}.limits.title`)}</h2>
              <p className={styles.sectionIntro}>{t(`pages.${id}.limits.intro`)}</p>
              <ul className={styles.limits}>
                {limits.map((line) => (
                  <li key={line}>{line}</li>
                ))}
              </ul>
            </div>
          </section>

          <nav className={styles.section} aria-label={t('pages.related.label')}>
            <div className={styles.narrow}>
              <h2 className={styles.sectionTitle}>{t('pages.related.title')}</h2>
              <ul className={styles.related}>
                {solution.related.map((other) => (
                  <li key={other}>
                    <Link
                      href={navPath(SOLUTIONS[other].path, locale)}
                      className={styles.relatedLink}
                    >
                      <span className={styles.relatedName}>{t(`pages.${other}.meta.name`)}</span>
                      <span className={styles.relatedBody}>{t(`pages.${other}.meta.short`)}</span>
                    </Link>
                  </li>
                ))}
                <li>
                  <Link href={navPath('/workspace/', locale)} className={styles.relatedLink}>
                    <span className={styles.relatedName}>{t('pages.related.workspaceName')}</span>
                    <span className={styles.relatedBody}>{t('pages.related.workspaceBody')}</span>
                  </Link>
                </li>
              </ul>
            </div>
          </nav>

          <FaqSection title={faq.title} intro={faq.intro} faqs={faq.items} />
          <CTASection />
        </div>
      </MainLayout>
    </AppLayout>
  );
};

export default SolutionPage;
