import type { ReasonList } from "@voxire/voxie/pos/reason/v1/types";

/** The lists a cashier picks a reason from. */
export type ReasonKind =
  | "void"
  | "refund"
  | "discount"
  | "cash"
  | "correction"
  | "waste"
  | "staff_meal";

/** The reason a cashier picks when none on the owner's list fits; it needs a note. */
export const OTHER_REASON = "other";

/**
 * The reasons the server ships in each list, by code. The till names them in
 * the cashier's language; any other reason is the owner's own words.
 */
export const BUILT_IN_REASONS: Record<ReasonKind, readonly string[]> = {
  void: [
    "entered_by_mistake",
    "customer_changed_mind",
    "customer_left",
    "kitchen_problem",
  ],
  refund: [
    "customer_complaint",
    "wrong_item",
    "quality_issue",
    "service_delay",
    "manager_decision",
  ],
  discount: [
    "regular_customer",
    "service_recovery",
    "promotion",
    "manager_offer",
  ],
  cash: [
    "small_purchase",
    "delivery_cost",
    "change_for_till",
    "count_correction",
  ],
  waste: ["expired", "damaged", "made_wrong", "sample"],
  staff_meal: ["shift_meal", "team_meal"],
  correction: [
    "entered_by_mistake",
    "duplicate_entry",
    "wrong_amount",
    "wrong_item",
  ],
};

/** The translation key for a reason the till names itself, or null for the owner's own words. */
export function builtInReasonKey(
  kind: ReasonKind,
  reason: string,
): string | null {
  if (reason === OTHER_REASON) return "reasons.other";
  return BUILT_IN_REASONS[kind].includes(reason)
    ? `reasons.${kind}.${reason}`
    : null;
}

/** The server's limit on a note, in characters. */
export const MAX_NOTE_LENGTH = 1000;

/** One reason a cashier can pick: what is sent, and how it reads. */
export interface ReasonOption {
  /** A built-in reason's code, the owner's own text, or Other. */
  value: string;
  /** The built-in code to translate, when the reason is built in. */
  code?: string;
  /** The owner's own text, when they wrote the reason. */
  label?: string;
}

/** What the cashier picked and the note they added. An empty reason means none yet. */
export interface ReasonChoice {
  reason: string;
  note: string;
}

export const NO_CHOICE: ReasonChoice = { reason: "", note: "" };

/**
 * The reasons offered, in the owner's order, with Other always last. A list
 * that could not be read offers Other alone. Two reasons that would send the
 * same value are offered once. The reason already picked stays on offer when
 * the owner's list changes under the cashier.
 */
export function reasonOptions(
  list: Pick<ReasonList, "reasons"> | undefined,
  picked = "",
): ReasonOption[] {
  const seen = new Set<string>([OTHER_REASON]);
  const options: ReasonOption[] = [];
  for (const reason of list?.reasons ?? []) {
    const value = reason.code || reason.label?.trim() || "";
    if (!value || seen.has(value)) continue;
    seen.add(value);
    options.push(
      reason.code ? { value, code: reason.code } : { value, label: value },
    );
  }
  if (picked && !seen.has(picked)) options.push({ value: picked });
  options.push({ value: OTHER_REASON });
  return options;
}

/** Whether the note is required for the reason picked. */
export function needsNote(choice: ReasonChoice): boolean {
  return choice.reason === OTHER_REASON;
}

/** Whether the choice can be sent: a reason picked, a note with Other, and a note that fits. */
export function choiceReady(choice: ReasonChoice): boolean {
  if (!choice.reason) return false;
  if ([...choice.note].length > MAX_NOTE_LENGTH) return false;
  return !needsNote(choice) || choice.note.trim() !== "";
}

/** The reason and note as they are sent; no note when it is blank. */
export function choicePayload(choice: ReasonChoice): {
  reason: string;
  note?: string;
} {
  const note = choice.note.trim();
  return note ? { reason: choice.reason, note } : { reason: choice.reason };
}
