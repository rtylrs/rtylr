import { describe, expect, it } from "vitest";
import ar from "../../../locales/ar/translation.json";
import en from "../../../locales/en/translation.json";
import fr from "../../../locales/fr/translation.json";
import {
  BUILT_IN_REASONS,
  builtInReasonKey,
  MAX_NOTE_LENGTH,
  OTHER_REASON,
  choicePayload,
  choiceReady,
  needsNote,
  reasonOptions,
} from "./reasonChoice";

describe("reason choices", () => {
  it("offers the list in order with Other last", () => {
    expect(
      reasonOptions({
        reasons: [{ code: "customer_left" }, { label: " Spilled drink " }],
      }),
    ).toEqual([
      { value: "customer_left", code: "customer_left" },
      { value: "Spilled drink", label: "Spilled drink" },
      { value: OTHER_REASON },
    ]);
  });

  it("keeps offering the reason picked when the owner's list changes under it", () => {
    expect(
      reasonOptions({ reasons: [{ code: "small_purchase" }] }, "Bank run"),
    ).toEqual([
      { value: "small_purchase", code: "small_purchase" },
      { value: "Bank run" },
      { value: OTHER_REASON },
    ]);
    expect(reasonOptions({ reasons: [] }, OTHER_REASON)).toEqual([
      { value: OTHER_REASON },
    ]);
    expect(reasonOptions({ reasons: [] }, "")).toEqual([
      { value: OTHER_REASON },
    ]);
  });

  it("offers Other alone when the list could not be read", () => {
    expect(reasonOptions(undefined)).toEqual([{ value: OTHER_REASON }]);
  });

  it("offers a value once, and never a second Other", () => {
    expect(
      reasonOptions({
        reasons: [
          { code: "promotion" },
          { label: "promotion" },
          { label: "other" },
          {},
        ],
      }),
    ).toEqual([
      { value: "promotion", code: "promotion" },
      { value: OTHER_REASON },
    ]);
  });

  it("needs a pick, and a note with Other", () => {
    expect(choiceReady({ reason: "", note: "x" })).toBe(false);
    expect(choiceReady({ reason: "customer_left", note: "" })).toBe(true);
    expect(needsNote({ reason: OTHER_REASON, note: "" })).toBe(true);
    expect(choiceReady({ reason: OTHER_REASON, note: "   " })).toBe(false);
    expect(choiceReady({ reason: OTHER_REASON, note: "burnt toast" })).toBe(
      true,
    );
    expect(
      choiceReady({ reason: "promotion", note: "é".repeat(MAX_NOTE_LENGTH) }),
    ).toBe(true);
    expect(
      choiceReady({
        reason: "promotion",
        note: "é".repeat(MAX_NOTE_LENGTH + 1),
      }),
    ).toBe(false);
  });

  it("sends the note trimmed, and none when blank", () => {
    expect(choicePayload({ reason: "customer_left", note: "  " })).toEqual({
      reason: "customer_left",
    });
    expect(
      choicePayload({ reason: OTHER_REASON, note: " burnt toast " }),
    ).toEqual({
      reason: OTHER_REASON,
      note: "burnt toast",
    });
  });

  it("names every built-in reason, and Other, in each language", () => {
    for (const [lang, tree] of Object.entries({ en, fr, ar })) {
      const reasons = tree.reasons as Record<string, unknown>;
      const named = (key: string): unknown =>
        key
          .split(".")
          .slice(1)
          .reduce<unknown>(
            (node, part) => (node as Record<string, unknown>)?.[part],
            reasons,
          );
      for (const [kind, codes] of Object.entries(BUILT_IN_REASONS)) {
        for (const code of [...codes, OTHER_REASON]) {
          const key = builtInReasonKey(
            kind as keyof typeof BUILT_IN_REASONS,
            code,
          );
          expect(typeof named(key ?? ""), `${lang} ${kind}.${code}`).toBe(
            "string",
          );
        }
      }
    }
  });
});
