const ADDRESS_LABEL = 'Delivery address: ';
const CURRENCY_LINE = /(?:^|\n)Display currency: [A-Z]{3}(?=\s|$)[\s\S]*$/;
// From the first tag to the end, as a reason can hold brackets of its own.
const STATUS_TAGS = /\s*\[(?:Voided|Discount|Held): [\s\S]*\]\s*$/;

export interface ParsedOrderNotes {
  note: string;
  deliveryAddress: string;
}

/**
 * The server keeps one notes text per order: the words someone typed, then for
 * a menu order the delivery address and display currency on lines of their own,
 * then a tag for each void, discount or hold.
 */
export function parseOrderNotes(notes: string | undefined): ParsedOrderNotes {
  const text = (notes ?? '').replace(/\r\n/g, '\n');
  // The tags come after the currency line, so cutting there drops both.
  const menuPart = text.replace(CURRENCY_LINE, '');
  const isMenuOrder = menuPart !== text;
  const lineStart = `\n${menuPart}`.lastIndexOf(`\n${ADDRESS_LABEL}`);
  if (!isMenuOrder) return { note: text.replace(STATUS_TAGS, '').trim(), deliveryAddress: '' };
  if (lineStart === -1) return { note: menuPart.trim(), deliveryAddress: '' };
  return {
    note: menuPart.slice(0, lineStart).trim(),
    deliveryAddress: menuPart.slice(lineStart + ADDRESS_LABEL.length).trim(),
  };
}
