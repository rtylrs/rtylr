const ADDRESS_LABEL = 'Delivery address: ';
const CURRENCY_LINE = /(?:^|\n)Display currency: [A-Z]{3}(?=\s|$)[\s\S]*$/;
const STATUS_TAGS = /(?:\s*\[(?:Voided|Discount|Held): [^[\]]*\])+\s*$/;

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
  const text = (notes ?? '').replace(/\r\n/g, '\n').replace(STATUS_TAGS, '');
  const menuPart = text.replace(CURRENCY_LINE, '');
  const isMenuOrder = menuPart !== text;
  const lineStart = `\n${menuPart}`.lastIndexOf(`\n${ADDRESS_LABEL}`);
  if (!isMenuOrder || lineStart === -1) return { note: menuPart.trim(), deliveryAddress: '' };
  return {
    note: menuPart.slice(0, lineStart).trim(),
    deliveryAddress: menuPart.slice(lineStart + ADDRESS_LABEL.length).trim(),
  };
}
