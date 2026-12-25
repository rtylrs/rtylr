import type { ReactElement } from 'react';

interface TypedTextProps {
  text: string;
  /** The element around the text. None when left out. */
  as?: 'bdi' | 'span' | 'strong';
  className?: string;
}

/**
 * Text typed by a person, for one of the `components` of `Trans`. `Trans`
 * parses its `values` as markup, so pass an empty value and give the text here:
 * whatever the translation holds inside the tag is dropped.
 */
export function TypedText({ text, as: Element, className }: TypedTextProps): ReactElement {
  return Element ? <Element className={className}>{text}</Element> : <>{text}</>;
}
