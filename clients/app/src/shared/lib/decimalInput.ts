/** Arabic-Indic and Persian digits as Latin ones. Everything else is left alone. */
export function latinDigits(text: string): string {
  return text
    .replace(/[٠-٩]/g, (d) => String(d.charCodeAt(0) - 0x0660))
    .replace(/[۰-۹]/g, (d) => String(d.charCodeAt(0) - 0x06f0));
}

/**
 * A number typed on any of our keyboards as plain text with Latin digits and a
 * point: Arabic-Indic digits are converted, and the first comma or Arabic
 * decimal mark becomes the point. It does not check that the text is a number,
 * and cannot tell a thousands comma from a decimal one: the caller decides.
 */
export function plainDecimal(text: string): string {
  return latinDigits(text.trim()).replace(/[,٫]/, '.');
}
