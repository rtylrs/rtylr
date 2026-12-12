import fs from "node:fs";
import path from "node:path";
import ts from "typescript";
import { describe, expect, it } from "vitest";

/**
 * POS had no locale files at all. `shared/services/api/i18next.ts` loads
 * `locales/<lang>/translation.json`, and `@voxire/i18n` already flips
 * `<html dir>` from the shared `language` cookie, so a cashier who chose
 * Arabic in the Portal got a right-to-left till with every word in English.
 *
 * Three things are checked, because each one alone has let this kind of gap
 * through elsewhere in the repo:
 *
 * - the three languages hold the same keys, and Arabic values are Arabic;
 * - every literal `t('…')` key in the source resolves in every language;
 * - no user-facing English is written straight into a component.
 *
 * The source is parsed with the TypeScript compiler rather than regexes. A
 * regex over TSX reads `): Promise<Result>` or `a > b && c < d` as JSX text,
 * and misses `label: t('…')` inside an object literal.
 */

const SRC = path.resolve(__dirname, "..");
const LOCALES = path.resolve(__dirname);
const LANGS = ["en", "fr", "ar"] as const;
type Lang = (typeof LANGS)[number];
type Flat = Record<string, string>;

/**
 * Files not yet converted. The work lands in three PRs; each one removes its
 * files from this list, and the last one deletes it. A listed file that no
 * longer has any English fails the run, so the list can only shrink.
 */
const PENDING: readonly string[] = [
  "features/inventory/index.tsx",
  "features/menu-items/index.tsx",
  "features/product-quick-edit/index.tsx",
  "features/rennili/CounterTicketQr.tsx",
  "features/rennili/RenniliQrCode.tsx",
  "features/settings/HardwareHealthCheck.tsx",
  "features/settings/index.tsx",
  "features/staff/index.tsx",
];

/**
 * Files that stay English on purpose, each with its reason. Unlike PENDING
 * this list is not expected to shrink on its own.
 *
 * ReceiptPreview mirrors the receipt the desktop printer prints, and the Rust
 * receipt builder prints English. Translating only the preview would show the
 * cashier a receipt the customer never gets.
 */
const ENGLISH_ON_PURPOSE: readonly string[] = [
  "shared/components/ReceiptPreview.tsx",
];

/** A regex that silently stops matching must not pass by finding nothing. */
// 300 literal keys after part 1 (selling flow), 600 after part 2 (orders and
// after-sale); part 3 only adds.
const MINIMUM_KEYS = 550;

/** Words that are names, not copy, and stay as written in every language. */
const NOT_COPY = new Set(["rtylr", "Rennili", "USD", "PIN", "GC", "XXXX"]);

/** JSX attributes a person reads or a screen reader announces. */
const READ_ATTRIBUTES = new Set([
  "placeholder",
  "title",
  "aria-label",
  "alt",
  "label",
]);

const PLURAL = /_(zero|one|two|few|many|other)$/;

function flatten(value: unknown, prefix = "", into: Flat = {}): Flat {
  if (value && typeof value === "object" && !Array.isArray(value)) {
    for (const [key, nested] of Object.entries(
      value as Record<string, unknown>,
    )) {
      flatten(nested, prefix ? `${prefix}.${key}` : key, into);
    }
  } else if (typeof value === "string") {
    into[prefix] = value;
  }
  return into;
}

function readLocale(lang: Lang): Flat {
  const file = path.join(LOCALES, lang, "translation.json");
  if (!fs.existsSync(file)) return {};
  return flatten(JSON.parse(fs.readFileSync(file, "utf8")));
}

const byLang = Object.fromEntries(
  LANGS.map((lang) => [lang, readLocale(lang)]),
) as Record<Lang, Flat>;

/** Plural forms differ per language, so keys are compared without them. */
function baseKeys(flat: Flat): string[] {
  return [
    ...new Set(Object.keys(flat).map((key) => key.replace(PLURAL, ""))),
  ].sort();
}

function resolves(flat: Flat, key: string): boolean {
  return key in flat || `${key}_other` in flat || `${key}_one` in flat;
}

function sourceFiles(dir: string = SRC): string[] {
  const out: string[] = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      if (entry.name === "node_modules" || entry.name === "test") continue;
      out.push(...sourceFiles(full));
    } else if (
      /\.tsx?$/.test(entry.name) &&
      !/\.(test|spec)\.tsx?$|\.d\.ts$/.test(entry.name)
    ) {
      out.push(full);
    }
  }
  return out;
}

function parse(file: string): ts.SourceFile {
  const kind = file.endsWith(".tsx") ? ts.ScriptKind.TSX : ts.ScriptKind.TS;
  return ts.createSourceFile(
    file,
    fs.readFileSync(file, "utf8"),
    ts.ScriptTarget.Latest,
    true,
    kind,
  );
}

function walk(node: ts.Node, visit: (node: ts.Node) => void): void {
  visit(node);
  ts.forEachChild(node, (child) => walk(child, visit));
}

function isTCall(node: ts.Node): node is ts.CallExpression {
  if (!ts.isCallExpression(node)) return false;
  const callee = node.expression;
  return (
    (ts.isIdentifier(callee) && callee.text === "t") ||
    (ts.isPropertyAccessExpression(callee) && callee.name.text === "t")
  );
}

function literalKeys(source: ts.SourceFile): string[] {
  const keys: string[] = [];
  const isLiteral = (
    node: ts.Node | undefined,
  ): node is ts.StringLiteral | ts.NoSubstitutionTemplateLiteral =>
    !!node &&
    (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node));
  walk(source, (node) => {
    // t("key") and i18n.t("key")
    if (isTCall(node) && isLiteral(node.arguments[0])) {
      keys.push(node.arguments[0].text);
    }
    // Keys carried to the screen instead of passed to t() directly:
    // new TranslatableError("English", "key") and { errorKey: "key" }.
    if (
      ts.isNewExpression(node) &&
      ts.isIdentifier(node.expression) &&
      node.expression.text === "TranslatableError" &&
      isLiteral(node.arguments?.[1])
    ) {
      keys.push(node.arguments[1].text);
    }
    if (
      ts.isPropertyAssignment(node) &&
      ts.isIdentifier(node.name) &&
      node.name.text === "errorKey" &&
      isLiteral(node.initializer)
    ) {
      keys.push(node.initializer.text);
    }
  });
  return keys;
}

function isCopy(text: string): boolean {
  // `&larr;` and friends are glyphs, not words.
  const words =
    text.replace(/&[a-z]+;/gi, "").match(/[A-Za-z][A-Za-z']+/g) ?? [];
  return words.some((word) => !NOT_COPY.has(word));
}

/** Every piece of user-facing English written straight into a file. */
function hardcodedEnglish(source: ts.SourceFile): string[] {
  const found: string[] = [];
  walk(source, (node) => {
    if (ts.isJsxText(node)) {
      const text = node.text.trim();
      if (text && isCopy(text)) found.push(text);
      return;
    }
    if (ts.isJsxAttribute(node) && READ_ATTRIBUTES.has(node.name.getText())) {
      const value = node.initializer;
      if (value && ts.isStringLiteral(value) && isCopy(value.text))
        found.push(value.text);
      return;
    }
    if (
      ts.isCallExpression(node) &&
      ts.isPropertyAccessExpression(node.expression) &&
      ts.isIdentifier(node.expression.expression) &&
      node.expression.expression.text === "toast"
    ) {
      const [first] = node.arguments;
      if (first && ts.isStringLiteral(first) && isCopy(first.text))
        found.push(first.text);
    }
  });
  return found;
}

const files = sourceFiles();
const relative = (file: string): string => path.relative(SRC, file);

describe("POS translations", () => {
  it("ships a translation file in every language", () => {
    for (const lang of LANGS) {
      expect(
        Object.keys(byLang[lang]).length,
        `${lang}/translation.json`,
      ).toBeGreaterThan(0);
    }
  });

  it("holds the same keys in every language", () => {
    const en = baseKeys(byLang.en);
    expect(baseKeys(byLang.fr)).toEqual(en);
    expect(baseKeys(byLang.ar)).toEqual(en);
  });

  it("has no empty values, and Arabic values are written in Arabic", () => {
    for (const lang of LANGS) {
      const empty = Object.entries(byLang[lang]).filter(
        ([, value]) => value.trim() === "",
      );
      expect(empty, `${lang} empty values`).toEqual([]);
    }
    const notArabic = Object.entries(byLang.ar).filter(
      ([, value]) =>
        isCopy(value.replace(/\{\{[^}]+\}\}/g, "")) && !/[؀-ۿ]/.test(value),
    );
    expect(notArabic, "ar values with no Arabic").toEqual([]);
  });

  it("isolates every placeholder in Arabic so values keep their own direction", () => {
    // Without U+2068 and U+2069 around it, "$5.00" inside an Arabic sentence
    // renders as "5.00$". English and French need no isolation.
    const bare = Object.entries(byLang.ar).filter(([, value]) =>
      value.replace(/⁨\{\{[^}]+\}\}⁩/g, "").includes("{{"),
    );
    expect(bare, "ar placeholders without isolation").toEqual([]);
  });

  it("resolves every literal t() key in every language", () => {
    const keys = new Set(files.flatMap((file) => literalKeys(parse(file))));
    expect(keys.size).toBeGreaterThanOrEqual(MINIMUM_KEYS);
    for (const lang of LANGS) {
      const missing = [...keys].filter((key) => !resolves(byLang[lang], key));
      expect(missing, `${lang} missing keys`).toEqual([]);
    }
  });

  it("writes no user-facing English straight into a converted file", () => {
    const offenders = files
      .filter((file) => !PENDING.includes(relative(file)))
      .filter((file) => !ENGLISH_ON_PURPOSE.includes(relative(file)))
      .map((file) => [relative(file), hardcodedEnglish(parse(file))] as const)
      .filter(([, found]) => found.length > 0);
    expect(Object.fromEntries(offenders)).toEqual({});
  });

  it("lays out converted files by reading direction, not by left and right", () => {
    // happy-dom applies no Tailwind, so a render cannot see a physical class;
    // the source is the only place this can be checked.
    const physical =
      /\b(ml|mr|pl|pr|rounded-l|rounded-r|border-l|border-r|space-x|inset-x)-[0-9a-z]|\btext-(left|right)\b|\b(left|right)-[0-9]/;
    // Icon components and text arrows only: a keyboard key name such as
    // 'ArrowRight' is not drawn on screen.
    const unmirroredArrow = /←|→|&larr;|&rarr;|<(Chevron|Arrow)(Left|Right)\b/;
    const offenders: string[] = [];
    for (const file of files) {
      if (!file.endsWith(".tsx") || PENDING.includes(relative(file))) continue;
      fs.readFileSync(file, "utf8")
        .split("\n")
        .forEach((line, index) => {
          if (/^\s*(\/\/|\*)/.test(line) || /^import /.test(line)) return;
          const arrow =
            unmirroredArrow.test(line) &&
            !line.includes("pos-directional-icon");
          if (physical.test(line) || arrow)
            offenders.push(`${relative(file)}:${index + 1}`);
        });
    }
    expect(offenders).toEqual([]);
  });

  it("lists only files that still have English to convert", () => {
    const done = PENDING.filter((name) => {
      const file = path.join(SRC, name);
      return !fs.existsSync(file) || hardcodedEnglish(parse(file)).length === 0;
    });
    expect(done, "remove these from PENDING").toEqual([]);
  });
});
