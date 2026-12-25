import type { ReactElement } from 'react';

interface TypedTextProps {
  text: string;
  className?: string;
}

/**
 * Text typed by a person, for one of the `components` of `Trans`. `Trans`
 * parses its `values` as markup, so pass an empty value and give the text here:
 * whatever the translation holds inside the tag is dropped. The text keeps its
 * own direction, so an English name reads right in an Arabic sentence.
 */
export function TypedText({ text, className }: TypedTextProps): ReactElement {
  return <bdi className={className}>{text}</bdi>;
}
