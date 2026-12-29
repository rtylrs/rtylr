/** What a line still misses, named after its message under `erp.lines`. */
export type LineProblem = 'product' | 'quantity' | 'quantityMin' | 'cost' | 'costNegative';
export type LineField = 'product' | 'quantity' | 'cost';

export interface LineValues {
  productId: string;
  quantity: string;
  /** Absent on forms that ask for no cost. */
  cost?: string;
  /** The smallest quantity the server keeps, where it has one. */
  minQuantity?: number;
}

export interface LineState {
  /** What the person was told about this line the last time they tried to save. */
  asked?: readonly LineProblem[];
  /** The line came from the server, so emptying it is a change and not a line never used. */
  saved?: boolean;
}

const FIELD_OF: Record<LineProblem, LineField> = {
  product: 'product',
  quantity: 'quantity',
  quantityMin: 'quantity',
  cost: 'cost',
  costNegative: 'cost',
};

export const fieldOf = (problem: LineProblem): LineField => FIELD_OF[problem];

/** A blank line nobody filled in. It is left out instead of being reported. */
export const isUnused = (values: LineValues, state: LineState): boolean =>
  !state.saved && !values.productId && !values.quantity.trim() && !values.cost?.trim();

export function lineProblems(values: LineValues, state: LineState): LineProblem[] {
  if (isUnused(values, state)) return [];
  const problems: LineProblem[] = [];
  const quantity = Number(values.quantity);
  if (!values.productId) problems.push('product');
  if (!Number.isFinite(quantity) || quantity <= 0) problems.push('quantity');
  else if (quantity < (values.minQuantity ?? 0)) problems.push('quantityMin');
  if (values.cost?.trim() === '') problems.push('cost');
  else if (Number(values.cost ?? 0) < 0) problems.push('costNegative');
  return problems;
}

/** The problems already pointed out that are still there: typing a value removes its message. */
export const shownProblems = (values: LineValues, state: LineState): LineProblem[] =>
  lineProblems(values, state).filter((problem) => state.asked?.includes(problem));
