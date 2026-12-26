import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

/**
 * A delivery on account reaches the till's totals and History with the type
 * `delivery_on_account` and the method `on_account`. Both are read as
 * `history.values.type.<type>` and `register.slip.methods.<method>`, and a
 * missing key falls back to the raw code, so the cashier would read
 * "delivery on account" in English and "on_account" in every language.
 */
const LANGS = ["en", "fr", "ar"] as const;

function translation(lang: (typeof LANGS)[number]) {
  const file = path.resolve(__dirname, lang, "translation.json");
  return JSON.parse(fs.readFileSync(file, "utf8"));
}

describe("delivery on account labels", () => {
  it.each(LANGS)("names the type and the method in %s", (lang) => {
    const t = translation(lang);
    const type: string = t.history.values.type.delivery_on_account;
    const method: string = t.register.slip.methods.on_account;

    expect(type).toBeTruthy();
    expect(method).toBeTruthy();
    expect(type).not.toMatch(/_/);
    expect(method).not.toMatch(/_/);
    if (lang === "ar") {
      expect(type).toMatch(/[\u0600-\u06FF]/);
      expect(method).toMatch(/[\u0600-\u06FF]/);
    }
  });

  it("uses the till's own words for on account in English", () => {
    const t = translation("en");
    expect(t.history.values.type.delivery_on_account).toBe("Delivery on account");
    expect(t.register.slip.methods.on_account).toBe("On account");
  });
});
