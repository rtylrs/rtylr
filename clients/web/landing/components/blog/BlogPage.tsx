import React from 'react';

import type { BlogPageProps } from '../../lib/blog/pages';
import { PageAlternates } from '../../hooks/useLanguageHref';
import AppLayout from '../Layout/AppLayout';
import MainLayout from '../../layouts/Main/MainLayout';
import BlogListing from './BlogListing';
import BlogPost from './BlogPost';

/** Every blog route in every locale renders through this one component. */
const BlogPage = (props: BlogPageProps): React.JSX.Element => (
  <PageAlternates.Provider value={props.alternates}>
    <AppLayout>
      <MainLayout>
        {props.kind === 'post' ? (
          <BlogPost
            post={props.post}
            publishedLabel={props.publishedLabel}
            updatedLabel={props.updatedLabel}
            related={props.related}
            alternates={props.alternates}
            linkedTags={props.linkedTags}
          />
        ) : (
          <BlogListing {...props} />
        )}
      </MainLayout>
    </AppLayout>
  </PageAlternates.Provider>
);

export default BlogPage;
