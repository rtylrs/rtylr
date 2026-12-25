import type { ReactNode } from 'react';
import { RootDocument, rootMetadata } from '../../components/root-document';

export const metadata = rootMetadata('en');

export default function EnglishRootLayout({ children }: Readonly<{ children: ReactNode }>) {
  return <RootDocument language="en">{children}</RootDocument>;
}
