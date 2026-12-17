import { describe, expect, it } from "vitest";
import { cleanAddresses, cleanReport } from "./addresses";

const KEY = "a1B2c3D4e5F6g7H8-made_up";

describe("cleanAddresses", () => {
  it.each([
    [
      `https://auth.rtylr.com/invite/${KEY}`,
      "https://auth.rtylr.com/invite/removed",
    ],
    [`/invite/${KEY}?lang=ar`, "/invite/removed?lang=ar"],
    [`/verify/${KEY}#top`, "/verify/removed#top"],
    [
      `https://rennili.rtylr.com/t/${KEY}`,
      "https://rennili.rtylr.com/t/removed",
    ],
    [`/pager/t/${KEY}`, "/pager/t/removed"],
    [
      `https://api.example.com/pager/v1/public/tickets/${KEY}`,
      "https://api.example.com/pager/v1/public/tickets/removed",
    ],
    [
      `https://api.example.com/pager/v1/public/tickets/${KEY}/acknowledge`,
      "https://api.example.com/pager/v1/public/tickets/removed/acknowledge",
    ],
    [
      "https://api.example.com/pos/gift-card/v1/gift-cards/4008123412341234/redeem",
      "https://api.example.com/pos/gift-card/v1/gift-cards/removed/redeem",
    ],
    [
      `/password-reset/confirm?token=${KEY}`,
      "/password-reset/confirm?token=removed",
    ],
    [`?token=${KEY}&lang=fr`, "?token=removed&lang=fr"],
    [`token=${KEY}`, "token=removed"],
    [
      "/verify?sent=1&email=basma%40example.com",
      "/verify?sent=1&email=removed",
    ],
    [
      "/register?name=basma@example.com&plan=pro",
      "/register?name=removed&plan=pro",
    ],
    ["/people/basma%40example.com/edit", "/people/removed/edit"],
    [
      `/callback?code=${KEY}&state=${KEY}`,
      "/callback?code=removed&state=removed",
    ],
    [`/callback#access_token=${KEY}`, "/callback#access_token=removed"],
    [
      `/menu/order-status/7?number=12&public_token=${KEY}&pager_token=${KEY}`,
      "/menu/order-status/7?number=12&public_token=removed&pager_token=removed",
    ],
    [
      `https://cdn.example.com/files/9?exp=1&sig=${KEY}`,
      "https://cdn.example.com/files/9?exp=1&sig=removed",
    ],
    [
      `wss://api.example.com/ws?ticket=${KEY}`,
      "wss://api.example.com/ws?ticket=removed",
    ],
    [
      `Failed to fetch https://auth.rtylr.com/invite/${KEY} (404)`,
      "Failed to fetch https://auth.rtylr.com/invite/removed (404)",
    ],
    [`Not found: "/invite/${KEY}"`, 'Not found: "/invite/removed"'],
  ])("%s", (address, cleaned) => {
    expect(cleanAddresses(address)).toBe(cleaned);
    expect(cleanAddresses(cleaned)).toBe(cleaned);
  });

  it("cleans an address inside another one", () => {
    const inner = encodeURIComponent(
      `https://app.rtylr.com/setup?slug=cafe&email=basma@example.com`,
    );
    const outer = `https://auth.rtylr.com/?redirect=dash&returnTo=${inner}`;
    const cleaned = cleanAddresses(outer);
    expect(decodeURIComponent(cleaned)).toBe(
      "https://auth.rtylr.com/?redirect=dash&returnTo=https://app.rtylr.com/setup?slug=cafe&email=removed",
    );
    expect(
      cleanAddresses(`/?returnTo=${encodeURIComponent(outer)}`),
    ).not.toContain("basma");
    expect(
      cleanAddresses(`/?returnTo=${encodeURIComponent(`/invite/${KEY}`)}`),
    ).not.toContain(KEY);
  });

  // Half of a character: `encodeURIComponent` throws on it.
  it.each([
    `/?returnTo=/invite/${KEY}\uD800`,
    `/?returnTo=/a\uD800b?token=${KEY}`,
  ])("never throws, and still keeps the key out", (text) => {
    expect(cleanAddresses(text)).not.toContain(KEY);
  });

  it("drops a value it cannot read", () => {
    expect(cleanAddresses("/?next=%E0%A4%A")).toBe("/?next=removed");
  });

  it.each([
    "https://app.rtylr.com/flow/p/12/board?view=3&filter=mine",
    "/t/42",
    "/password-reset/confirm",
    "https://api.example.com/common/auth/v1/invite/accept",
    "https://api.example.com/hub/team/invitations/v1/invitations/verify",
    "https://app.rtylr.com/assets/index-Bx12Yz.js",
    "/node_modules/@sentry/react/build/index.js",
    "/node_modules/.pnpm/react@19.2.0/node_modules/react/index.js",
    "https://www.google.com/?utm_source=google&utm_campaign=spring",
    'Cannot read properties of undefined (reading "id")',
    "",
  ])("leaves %s as it is", (text) => {
    expect(cleanAddresses(text)).toBe(text);
  });
});

describe("cleanReport", () => {
  it("cleans every text, names included, and leaves the report it was given alone", () => {
    const report = {
      url: `/invite/${KEY}`,
      list: [{ to: `/verify?token=${KEY}` }],
      [`https://auth.rtylr.com/invite/${KEY}`]: 1,
      count: 3,
      none: null,
    };
    const cleaned = cleanReport(report);
    expect(JSON.stringify(cleaned)).not.toContain(KEY);
    expect(cleaned).toMatchObject({
      count: 3,
      none: null,
      list: [{ to: "/verify?token=removed" }],
    });
    expect(report.url).toContain(KEY);
  });

  it("copes with a report that contains itself", () => {
    const report: Record<string, unknown> = { url: `/invite/${KEY}` };
    report.self = report;
    const cleaned = cleanReport(report);
    expect(cleaned.url).toBe("/invite/removed");
    expect(cleaned.self).toBe(cleaned);
  });
});
