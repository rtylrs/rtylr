import React from 'react';
import { motion } from 'motion/react';
import { useTranslation } from 'react-i18next';
import { useRouter } from 'next/router';
import { APP_URLS } from '@voxire/config';
import { navigateExternal } from '../../lib/navigation';
import AppLayout from '../../components/Layout/AppLayout';
import MainLayout from '../../layouts/Main/MainLayout';
import HelmetContainer from '../../components/HelmetContainer';
import FaqSection from '../../components/FaqSection/FaqSection';
import { useFaq } from '../../lib/faqs';
import { aboutPageSchema } from '../../lib/structured-data';
import {
  blurFadeIn,
  staggerBlur,
  viewportOnce,
  slideInLeft,
  slideInRight,
} from '../../lib/animations';
import Lines from '../../components/text/Lines';
import styles from './about.module.scss';

// The app lists are product names, not copy. Label and description
// resolve from about.clusters, matched by position.
const CLUSTER_APPS: string[][] = [
  ['POS', 'CRM'],
  ['ERP', 'Finance'],
  ['HR', 'Flow', 'Insights'],
];

const AboutPage = (): React.JSX.Element => {
  const { t } = useTranslation();
  const faq = useFaq('about');
  const clusters = t('about.clusters', { returnObjects: true }) as unknown as {
    label: string;
    description: string;
  }[];
  const values = t('about.values', { returnObjects: true }) as unknown as {
    title: string;
    body: string;
  }[];
  // returnObjects is typed as a loose object, so the list is narrowed here
  // rather than asserted: a locale that held a string would render nothing
  // instead of failing the export.
  const story: unknown = t('about.story.paragraphs', { returnObjects: true });
  const storyParagraphs = Array.isArray(story)
    ? story.filter((p): p is string => typeof p === 'string')
    : [];
  const router = useRouter();

  const handleGetStarted = (): void => {
    navigateExternal(`${APP_URLS.auth}/register`);
  };

  const handleBookDemo = (): void => {
    void router.push('/demo');
  };

  return (
    <AppLayout>
      <MainLayout>
        <HelmetContainer
          title={t('about.meta.title')}
          description={t('about.meta.description')}
          canonical="https://rtylr.com/about/"
          structuredData={aboutPageSchema({ description: t('about.meta.description') })}
        />

        <div className={styles.aboutPage}>
          {/* Hero */}
          <motion.section
            className={styles.hero}
            initial="hidden"
            animate="visible"
            variants={staggerBlur}
          >
            <div className={styles.heroInner}>
              <motion.span className={styles.heroEyebrow} variants={blurFadeIn}>
                <span className={styles.eyebrowDot} />
                {t('about.hero.eyebrow')}
              </motion.span>
              <motion.h1 className={styles.heroTitle} variants={blurFadeIn}>
                <Lines text={t('about.hero.title')} />
              </motion.h1>
              <motion.p className={styles.heroSubtitle} variants={blurFadeIn}>
                {t('about.hero.subtitle')}
              </motion.p>
            </div>
          </motion.section>

          {/* Mission */}
          <motion.section
            className={styles.missionSection}
            initial="hidden"
            whileInView="visible"
            viewport={viewportOnce}
            variants={staggerBlur}
          >
            <div className={styles.sectionContainer}>
              <div className={styles.missionGrid}>
                <motion.div className={styles.missionLeft} variants={slideInLeft}>
                  <span className={styles.sectionLabel}>{t('about.mission.eyebrow')}</span>
                  <h2 className={styles.missionTitle}>{t('about.mission.title')}</h2>
                  <p className={styles.missionBody}>{t('about.mission.body')}</p>
                </motion.div>
              </div>
            </div>
          </motion.section>

          {/* Story */}
          <motion.section
            className={styles.storySection}
            initial="hidden"
            whileInView="visible"
            viewport={viewportOnce}
            variants={staggerBlur}
          >
            <div className={styles.sectionContainer}>
              <motion.span className={styles.sectionLabel} variants={blurFadeIn}>
                {t('about.story.eyebrow')}
              </motion.span>
              <motion.h2 className={styles.storyTitle} variants={blurFadeIn}>
                {t('about.story.title')}
              </motion.h2>
              <motion.div className={styles.storyBody} variants={blurFadeIn}>
                {storyParagraphs.map((paragraph) => (
                  <p key={paragraph}>{paragraph}</p>
                ))}
              </motion.div>
            </div>
          </motion.section>

          {/* Product clusters */}
          <motion.section
            className={styles.productsSection}
            initial="hidden"
            whileInView="visible"
            viewport={viewportOnce}
            variants={staggerBlur}
          >
            <div className={styles.sectionContainer}>
              <motion.span className={styles.sectionLabel} variants={blurFadeIn}>
                {t('about.platform.eyebrow')}
              </motion.span>
              <motion.h2 className={styles.sectionTitle} variants={blurFadeIn}>
                {t('about.platform.title')}
              </motion.h2>
              <div className={styles.productsGrid}>
                {CLUSTER_APPS.map((apps, ci) => (
                  <motion.div
                    key={clusters[ci].label}
                    className={styles.productCard}
                    variants={blurFadeIn}
                  >
                    <div className={styles.productCardTop}>
                      <h3 className={styles.productCardLabel}>{clusters[ci].label}</h3>
                      <div className={styles.productPills}>
                        {apps.map((app) => (
                          <span key={app} className={styles.appPill}>
                            {app}
                          </span>
                        ))}
                      </div>
                    </div>
                    <p className={styles.productCardDescription}>{clusters[ci].description}</p>
                  </motion.div>
                ))}
              </div>
            </div>
          </motion.section>

          {/* Values */}
          <motion.section
            className={styles.valuesSection}
            initial="hidden"
            whileInView="visible"
            viewport={viewportOnce}
            variants={staggerBlur}
          >
            <div className={styles.sectionContainer}>
              <motion.span className={styles.sectionLabel} variants={blurFadeIn}>
                Values
              </motion.span>
              <motion.h2 className={styles.sectionTitle} variants={blurFadeIn}>
                {t('about.valuesTitle')}
              </motion.h2>
              <div className={styles.valuesGrid}>
                {values.map((value) => (
                  <motion.div key={value.title} className={styles.valueCard} variants={blurFadeIn}>
                    <div className={styles.valueDot} aria-hidden="true" />
                    <h3 className={styles.valueTitle}>{value.title}</h3>
                    <p className={styles.valueBody}>{value.body}</p>
                  </motion.div>
                ))}
              </div>
            </div>
          </motion.section>

          <FaqSection title={faq.title} intro={faq.intro} faqs={faq.items} />

          {/* CTA */}
          <motion.section
            className={styles.ctaSection}
            initial="hidden"
            whileInView="visible"
            viewport={viewportOnce}
            variants={staggerBlur}
          >
            <div className={styles.sectionContainer}>
              <motion.div className={styles.ctaInner} variants={blurFadeIn}>
                <h2 className={styles.ctaTitle}>{t('about.cta.title')}</h2>
                <p className={styles.ctaSubtitle}>{t('about.cta.subtitle')}</p>
                <div className={styles.ctaButtons}>
                  <button className={styles.ctaPrimary} onClick={handleGetStarted}>
                    {t('common.cta.getStarted')}
                  </button>
                  <button className={styles.ctaSecondary} onClick={handleBookDemo}>
                    {t('common.cta.bookDemo')}
                  </button>
                </div>
              </motion.div>
            </div>
          </motion.section>
        </div>
      </MainLayout>
    </AppLayout>
  );
};

export default AboutPage;
