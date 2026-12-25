import Link from 'next/link';
import React from 'react';
import { useTranslation } from 'react-i18next';

import { cn } from '../../lib/cn';
import { blogCollectionSchema } from '../../lib/structured-data';
import type { BlogPageProps } from '../../lib/blog/pages';
import { tagLabel } from '../../lib/blog/tags';
import {
  authorById,
  blogPath,
  postPath,
  segmentById,
  type BlogLocale,
  type SegmentId,
} from '../../lib/blog/types';
import HelmetContainer from '../HelmetContainer';
import PostCard from './PostCard';
import styles from './Blog.module.scss';

type ListingProps = Exclude<BlogPageProps, { kind: 'post' }>;

function SegmentNav({
  locale,
  segments,
  current,
}: {
  locale: BlogLocale;
  segments: SegmentId[];
  current?: SegmentId;
}): React.JSX.Element {
  const { t } = useTranslation();
  return (
    <nav className={styles.segmentNav} aria-label={t('blog.sections.navLabel')}>
      <Link href={blogPath(locale)} aria-current={current ? undefined : 'page'}>
        {t('blog.sections.all')}
      </Link>
      {segments.map((id) => (
        <Link
          key={id}
          href={blogPath(locale, `${segmentById(id).slug}/`)}
          aria-current={current === id ? 'page' : undefined}
        >
          {t(`blog.segments.${id}.label`)}
        </Link>
      ))}
    </nav>
  );
}

export function BlogListing(props: ListingProps): React.JSX.Element {
  const { t } = useTranslation();
  const { locale, posts, segments } = props;

  // Everything that differs between the four listing kinds, in one place.
  let rest = '';
  let eyebrow = '';
  let title = '';
  let intro: React.ReactNode = null;
  let metaTitle = '';
  let metaDescription = '';
  let heading = t('blog.sections.latest');
  let crumb = '';
  switch (props.kind) {
    case 'index':
      eyebrow = t('blog.hero.eyebrow');
      title = t('blog.hero.title');
      metaTitle = t('blog.meta.title');
      metaDescription = t('blog.meta.description');
      intro = <p className={styles.heroSubtitle}>{t('blog.hero.subtitle')}</p>;
      break;
    case 'segment':
      rest = `${segmentById(props.segment).slug}/`;
      eyebrow = t(`blog.segments.${props.segment}.label`);
      title = t(`blog.segments.${props.segment}.title`);
      metaTitle = t(`blog.segments.${props.segment}.metaTitle`);
      metaDescription = t(`blog.segments.${props.segment}.metaDescription`);
      intro = <p className={styles.heroSubtitle}>{t(`blog.segments.${props.segment}.intro`)}</p>;
      crumb = eyebrow;
      break;
    case 'tag': {
      const label = tagLabel(props.tag, locale);
      rest = `tag/${props.tag}/`;
      eyebrow = t('blog.tag.eyebrow');
      title = label;
      metaTitle = t('blog.tag.metaTitle', { tag: label });
      metaDescription = t('blog.tag.metaDescription', { tag: label });
      intro = <p className={styles.heroSubtitle}>{t('blog.tag.intro', { tag: label })}</p>;
      heading = t('blog.tag.heading', { tag: label });
      crumb = label;
      break;
    }
    case 'author': {
      const author = authorById(props.author);
      const key = author?.key ?? 'abed';
      const name = t(`blog.authors.${key}.name`);
      rest = `author/${props.author}/`;
      eyebrow = t('blog.authors.eyebrow');
      title = name;
      metaTitle = t(`blog.authors.${key}.metaTitle`);
      metaDescription = t(`blog.authors.${key}.metaDescription`);
      intro = (
        <>
          <p className={styles.heroRole}>{t(`blog.authors.${key}.role`)}</p>
          <p className={styles.heroSubtitle}>{t(`blog.authors.${key}.bio`)}</p>
          {author && author.links.length > 0 && (
            <p className={styles.authorLinks}>
              <span>{t('blog.authors.links')}:</span>
              {author.links.map((l) => (
                <a key={l.href} href={l.href} rel="me noopener" target="_blank">
                  {l.label}
                </a>
              ))}
            </p>
          )}
        </>
      );
      heading = t('blog.authors.heading', { name });
      crumb = name;
      break;
    }
  }

  const path = blogPath(locale, rest);
  // The index leads with its newest post inside the masthead; every other
  // listing is a plain grid.
  const [lead, ...others] = props.kind === 'index' ? posts : [];
  const grid = props.kind === 'index' ? others : posts;

  return (
    <>
      <HelmetContainer
        title={metaTitle}
        description={metaDescription}
        canonical={`https://rtylr.com${blogPath('en', rest)}`}
        structuredData={blogCollectionSchema({
          name: metaTitle,
          path,
          description: metaDescription,
          inLanguage: locale,
          posts: posts.map((p) => ({ title: p.title, path: postPath(p), datePublished: p.date })),
          breadcrumbs: [
            { label: 'rtylr', path: '/' },
            { label: t('blog.post.allPosts'), path: blogPath(locale) },
            ...(crumb ? [{ label: crumb, path }] : []),
          ],
        })}
      />

      <div className={styles.page}>
        <header
          className={cn(styles.mast, props.kind === 'segment' && styles[`seg_${props.segment}`])}
        >
          <p className={styles.mastLine}>
            <span className={styles.mastEyebrow}>{eyebrow}</span>
            {props.alternates.length > 0 && (
              <span className={styles.otherLanguages}>
                {props.alternates.map((alt) => (
                  <Link
                    key={alt.locale}
                    href={alt.path}
                    className={styles.otherLanguage}
                    hrefLang={alt.locale}
                    lang={alt.locale}
                  >
                    {t(`blog.sections.otherLanguage.${alt.locale}`)}
                  </Link>
                ))}
              </span>
            )}
          </p>
          <h1 className={styles.heroTitle}>{title}</h1>
          <div className={styles.mastFoot}>
            <div className={styles.mastIntro}>{intro}</div>
            <SegmentNav
              locale={locale}
              segments={segments}
              current={props.kind === 'segment' ? props.segment : undefined}
            />
          </div>
        </header>

        {lead && (
          <section className={styles.leadSection}>
            <PostCard post={lead} variant="lead" />
          </section>
        )}

        {grid.length > 0 && (
          <section className={styles.gridSection}>
            <h2 className={styles.sectionTitle}>{heading}</h2>
            <div className={styles.grid}>
              {grid.map((post, i) => (
                <PostCard
                  key={post.slug}
                  post={post}
                  // Every third row opens with a wide card, so the grid has rhythm.
                  variant={i % 5 === 0 && grid.length > 2 ? 'wide' : 'normal'}
                />
              ))}
            </div>
          </section>
        )}

        {props.kind === 'index' && segments.length > 0 && (
          <section className={styles.segments}>
            <h2 className={styles.sectionTitle}>{t('blog.sections.title')}</h2>
            <div className={styles.segmentGrid}>
              {segments.map((id) => (
                <Link
                  key={id}
                  href={blogPath(locale, `${segmentById(id).slug}/`)}
                  className={cn(styles.segmentCard, styles[`seg_${id}`])}
                >
                  <span className={styles.label}>{t(`blog.segments.${id}.label`)}</span>
                  <h3 className={styles.cardTitle}>{t(`blog.segments.${id}.title`)}</h3>
                  <p className={styles.cardExcerpt}>{t(`blog.segments.${id}.intro`)}</p>
                  <span className={styles.more}>{t('blog.sections.browse')}</span>
                </Link>
              ))}
            </div>
          </section>
        )}

        {props.kind === 'index' && (
          <section className={styles.about}>
            <h2 className={styles.sectionTitle}>{t('blog.sections.about')}</h2>
            <p>{t('blog.hero.intro')}</p>
          </section>
        )}
      </div>
    </>
  );
}

export default BlogListing;
