import type { ReasonList, SaveReason } from '@voxire/voxie/pos/reason/v1/types';

/** The lists the owner edits, in the order the page shows them. */
export const REASON_KINDS = [
  'void',
  'refund',
  'discount',
  'cash',
  'waste',
  'staff_meal',
  'correction',
] as const;
export type ReasonKind = (typeof REASON_KINDS)[number];

/** The server's limits on one list. */
export const MAX_REASONS = 50;
export const MAX_LABEL_LENGTH = 120;

/** The reason the till always adds last; an owner cannot write it out. */
const OTHER = 'other';

/** One reason in the editor: a built-in reason by code, or the owner's own text. */
export type EditableReason = { kind: 'builtIn'; code: string } | { kind: 'own'; label: string };

export type AddProblem = 'empty' | 'tooLong' | 'duplicate' | 'reserved' | 'full';

export function fromList(list: ReasonList): EditableReason[] {
  return (list.reasons ?? []).flatMap((reason): EditableReason[] => {
    if (reason.code) return [{ kind: 'builtIn', code: reason.code }];
    if (reason.label) return [{ kind: 'own', label: reason.label }];
    return [];
  });
}

export function toSave(reasons: EditableReason[]): SaveReason[] {
  return reasons.map((reason) =>
    reason.kind === 'builtIn' ? { code: reason.code } : { label: reason.label }
  );
}

export function sameReasons(a: EditableReason[], b: EditableReason[]): boolean {
  return a.length === b.length && a.every((reason, i) => reasonKey(reason) === reasonKey(b[i]));
}

export function reasonKey(reason: EditableReason): string {
  return reason.kind === 'builtIn' ? `code:${reason.code}` : `label:${reason.label.toLowerCase()}`;
}

/** Why a label cannot be added to the list, or null when it can. */
export function addProblem(reasons: EditableReason[], text: string): AddProblem | null {
  const label = text.trim();
  if (!label) return 'empty';
  if ([...label].length > MAX_LABEL_LENGTH) return 'tooLong';
  if (label.toLowerCase() === OTHER) return 'reserved';
  if (reasons.length >= MAX_REASONS) return 'full';
  const key = `label:${label.toLowerCase()}`;
  if (reasons.some((reason) => reasonKey(reason) === key)) return 'duplicate';
  return null;
}

export function addOwn(reasons: EditableReason[], text: string): EditableReason[] {
  return [...reasons, { kind: 'own', label: text.trim() }];
}

export function addBuiltIn(reasons: EditableReason[], code: string): EditableReason[] {
  if (reasons.length >= MAX_REASONS) return reasons;
  if (reasons.some((reason) => reason.kind === 'builtIn' && reason.code === code)) return reasons;
  return [...reasons, { kind: 'builtIn', code }];
}

export function removeAt(reasons: EditableReason[], index: number): EditableReason[] {
  return reasons.filter((_, i) => i !== index);
}

/** Moves the reason at index by delta places, staying inside the list. */
export function move(reasons: EditableReason[], index: number, delta: -1 | 1): EditableReason[] {
  const target = index + delta;
  if (index < 0 || index >= reasons.length || target < 0 || target >= reasons.length) {
    return reasons;
  }
  const next = [...reasons];
  [next[index], next[target]] = [next[target], next[index]];
  return next;
}

/** The built-in reasons the owner removed, in their own order, to offer back. */
export function removedBuiltIns(reasons: EditableReason[], builtIn: string[]): string[] {
  const kept = new Set(
    reasons.flatMap((reason) => (reason.kind === 'builtIn' ? [reason.code] : []))
  );
  return builtIn.filter((code) => !kept.has(code));
}
