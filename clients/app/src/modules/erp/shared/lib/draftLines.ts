import { readExactAmount, readsTwoWays } from '../../../../shared/lib/amountText';

/** What is still missing or unclear in a line. `LineProblems` holds the message of each. */
export type LineProblem =
  | 'product'
  | 'quantity'
  | 'quantityMin'
  | 'quantityUnclear'
  | 'quantityTwoWays'
  | 'cost'
  | 'costNegative'
  | 'costUnclear'
  | 'costTwoWays';
export type LineField = 'product' | 'quantity' | 'cost';

/** A line as it was typed. */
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
  quantityUnclear: 'quantity',
  quantityTwoWays: 'quantity',
  cost: 'cost',
  costNegative: 'cost',
  costUnclear: 'cost',
  costTwoWays: 'cost',
};

export const fieldOf = (problem: LineProblem): LineField => FIELD_OF[problem];

/** A blank line nobody filled in. It is left out instead of being reported. */
export const isUnused = (values: LineValues, state: LineState): boolean =>
  !state.saved && !values.productId && !values.quantity.trim() && !values.cost?.trim();

/** The decimals the server keeps. */
const QUANTITY_DECIMALS = 3;
const COST_DECIMALS = 2;
const NEGATIVE = /^\s*[-\u2212]/;

function read(typed: string, decimals: number, decimal: string): number | undefined {
  const text = readExactAmount(typed, decimals, decimal);
  return text === undefined ? undefined : Number(text);
}

function quantityProblem(values: LineValues, decimal: string): LineProblem | undefined {
  const { quantity, minQuantity = 0 } = values;
  if (!quantity.trim() || NEGATIVE.test(quantity)) return 'quantity';
  if (readsTwoWays(quantity, decimal)) return 'quantityTwoWays';
  // Read with more decimals than are kept, so a quantity that is too small is told as that.
  const typed = read(quantity, 9, decimal);
  if (typed === 0) return 'quantity';
  if (typed !== undefined && typed < minQuantity) return 'quantityMin';
  return read(quantity, QUANTITY_DECIMALS, decimal) === undefined ? 'quantityUnclear' : undefined;
}

function costProblem(cost: string | undefined, decimal: string): LineProblem | undefined {
  if (cost === undefined) return undefined;
  if (!cost.trim()) return 'cost';
  if (NEGATIVE.test(cost)) return 'costNegative';
  if (readsTwoWays(cost, decimal)) return 'costTwoWays';
  return read(cost, COST_DECIMALS, decimal) === undefined ? 'costUnclear' : undefined;
}

/** `decimal` is the decimal mark of the language of the screen. */
export function lineProblems(values: LineValues, state: LineState, decimal: string): LineProblem[] {
  if (isUnused(values, state)) return [];
  return [
    values.productId ? undefined : ('product' as const),
    quantityProblem(values, decimal),
    costProblem(values.cost, decimal),
  ].filter((problem) => problem !== undefined);
}

/** The numbers of a line that has no problems. */
export function readLine(
  values: Pick<LineValues, 'quantity' | 'cost'>,
  decimal: string
): { quantity: number; cost: number } {
  return {
    quantity: read(values.quantity, QUANTITY_DECIMALS, decimal) ?? 0,
    cost: read(values.cost ?? '', COST_DECIMALS, decimal) ?? 0,
  };
}

/** The problems already pointed out that are still there: typing a value removes its message. */
export const shownProblems = (
  values: LineValues,
  state: LineState,
  decimal: string
): LineProblem[] =>
  lineProblems(values, state, decimal).filter((problem) => state.asked?.includes(problem));
