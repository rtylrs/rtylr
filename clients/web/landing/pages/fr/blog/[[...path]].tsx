import BlogPage from '../../../components/blog/BlogPage';
import { blogStaticPaths, blogStaticProps } from '../../../lib/blog/pages';

/**
 * The French blog. A real route rather than an entry in pages/[locale], for
 * the same reason as pages/ar/blog: posts are written per post, one fr.json
 * beside each en.json, and a post with no French file exports no French page.
 */
export const getStaticPaths = blogStaticPaths('fr');
export const getStaticProps = blogStaticProps('fr');

export default BlogPage;
