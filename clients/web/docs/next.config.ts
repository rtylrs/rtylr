import type { NextConfig } from 'next';

const nextConfig: NextConfig = {
  output: 'export',
  trailingSlash: true,
  images: {
    unoptimized: true,
  },
  experimental: {
    // Each language has its own root layout, so the 404 page needs a file of its own.
    globalNotFound: true,
  },
};

export default nextConfig;
