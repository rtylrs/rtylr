// Ids only. This is module scope, evaluated before i18next has a language, so
// the labels live at crm.segmentFields.<id> and are read where they render.
//
// Only fields onion's segmentrules package evaluates belong here. A field it
// has no column for is dropped from the WHERE fragment, and with no other rule
// present the segment falls back to listing every active customer (B42-R07),
// so offering an unevaluated field silently returns the wrong audience.
export const SEGMENT_RULE_FIELDS = ['totalSpent', 'visits', 'loyaltyPoints', 'tier'] as const;

export type SegmentRuleField = (typeof SEGMENT_RULE_FIELDS)[number];

export const SEGMENT_RULE_OPERATORS = ['>', '<', '=', '!='] as const;
export type SegmentRuleOperator = (typeof SEGMENT_RULE_OPERATORS)[number];

// Words, not signs: a browser draws `>` as `<` in a right to left line.
export const SEGMENT_OPERATOR_LABEL_KEYS: Record<SegmentRuleOperator, string> = {
  '>': 'crm.segmentOperators.gt',
  '<': 'crm.segmentOperators.lt',
  '=': 'crm.segmentOperators.eq',
  '!=': 'crm.segmentOperators.ne',
};

export const SEGMENT_RULE_OPERATORS_BY_FIELD: Record<
  SegmentRuleField,
  readonly SegmentRuleOperator[]
> = {
  totalSpent: ['>', '<', '=', '!='],
  visits: ['>', '<', '=', '!='],
  loyaltyPoints: ['>', '<', '=', '!='],
  tier: ['=', '!='],
};

export const SEGMENT_RULE_VALUES: Record<SegmentRuleField, readonly string[]> = {
  totalSpent: ['100', '250', '500', '1000', '2500'],
  visits: ['1', '3', '5', '10', '20'],
  loyaltyPoints: ['100', '250', '500', '1000', '2500'],
  tier: ['Bronze', 'Silver', 'Gold', 'Platinum'],
};

export interface SegmentRule {
  id: number;
  field: SegmentRuleField;
  operator: SegmentRuleOperator;
  value: string;
}

export function getSegmentRuleOperators(field: string): readonly SegmentRuleOperator[] {
  return SEGMENT_RULE_OPERATORS_BY_FIELD[field as SegmentRuleField] ?? SEGMENT_RULE_OPERATORS;
}

export function serializeSegmentRule(rule: {
  field: string;
  operator: string;
  value: string;
}): string {
  return `${rule.field} ${rule.operator} ${rule.value.trim()}`;
}
