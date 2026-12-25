/**
 * The brand's other names and its official profiles, in one place.
 *
 * rtylr is said "retailer", and people type what they hear. Search Console
 * showed impressions for "rtler", "rtyr", "rtyrr" and "trlr" with no clicks,
 * because nothing on the site told a search engine those spellings mean this
 * product. The names below go into the Organization and WebSite schema as
 * `alternateName`, and the same names are stated in visible text on /about/,
 * since schema may only describe what a page renders.
 *
 * Only add a profile here after opening it and confirming it is ours. A
 * `sameAs` that points at somebody else's account tells Google the two are
 * the same entity.
 */
export const BRAND_ALTERNATE_NAMES: readonly string[] = ['RTYLR', 'Rtylr', 'ريتيلر'];

export const BRAND_PROFILES: readonly string[] = [
  'https://voxire.com',
  'https://x.com/tryrtylr',
  'https://www.linkedin.com/company/rtylr',
];
