/** Text people can type that looks like markup or like a placeholder. */
export function markupLikeText(tag: string, placeholder: string): string[] {
  return [
    `<${tag} style="x">q</${tag}>`,
    `Fix the <${tag} board`,
    `</${tag}> stray close`,
    `{{${placeholder}}} and {{name}}`,
    '<b>bold</b> <i>urgent</i><br/>',
    'Tom & Jerry &amp; &lt;co&gt;',
  ];
}
