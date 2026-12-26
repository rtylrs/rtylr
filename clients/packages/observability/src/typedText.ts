import type { Breadcrumb, Event, StackFrame } from "@sentry/react";
import { cleanAddresses } from "./addresses";

// The message of an error can quote what somebody typed: the name of a file, a
// row that cannot be drawn, a reply that is not JSON. Nothing in the text says
// which words are theirs, so only messages known here are told, in our words.

const REMOVED = "Message removed";

/**
 * Messages of our own errors, whole and word for word. Add one here to read it
 * in reports. An exact text cannot hold a typed value; a pattern could.
 */
const OUR_MESSAGES = new Set(["A notification row could not be drawn"]);

const KNOWN_MESSAGES: Array<[RegExp, (...found: string[]) => string]> = [
  [
    /^Cannot (read|set) propert(?:ies|y .*) of (undefined|null)\b/,
    (verb, value) => `Cannot ${verb} properties of ${value}`,
  ],
  [
    /^(undefined|null) is not an object\b/,
    (value) => `${value} is not an object`,
  ],
  [/ is not a function\b/, () => "Not a function"],
  [/ is not iterable\b/, () => "Not iterable"],
  [/ is not defined$/, () => "Not defined"],
  [
    /^Maximum call stack size exceeded/,
    () => "Maximum call stack size exceeded",
  ],
  [/^Invalid time value/, () => "Invalid time value"],
  [
    /not valid JSON|in JSON at|JSON input|^JSON[ .]parse/i,
    () => "Invalid JSON",
  ],
  [/^Minified React error #(\d+)/, (code) => `Minified React error #${code}`],
  [
    /^(?:HTTP(?: error)?|Request failed with status(?: code)?) (\d{3})\b/,
    (status) => `Request failed with status ${status}`,
  ],
  [
    /dynamically imported module: (https?:\/\/[^\s?#]+\.(?:m?js|css))/,
    (address) => `Failed to load ${cleanAddresses(address)}`,
  ],
  [/^Importing a module script failed/, () => "Failed to load a script"],
  [/^(?:Failed to fetch|Network Error)$/, () => "Failed to fetch"],
  [
    /^Failed to execute '(\w+)' on '(\w+)'/,
    (method, owner) => `Failed to execute '${method}' on '${owner}'`,
  ],
];

function describeMessage(message: unknown): string {
  if (typeof message !== "string") return REMOVED;
  if (OUR_MESSAGES.has(message)) return message;
  for (const [pattern, describe] of KNOWN_MESSAGES) {
    const found = pattern.exec(message);
    if (found) return describe(...found.slice(1));
  }
  return REMOVED;
}

/** The name of an error is one word of code. Anything else can be a sentence. */
function describeName(name: unknown): string {
  return typeof name === "string" && /^[\w$.]{1,64}$/.test(name)
    ? name
    : "Error";
}

/** The page and the names of its parameters: a search holds what was typed. */
function withoutValues(address: string): string {
  const [page = "", query] = (address.split("#")[0] ?? "").split(/\?(.*)/s);
  if (!query) return page;
  const names = query
    .split("&")
    .map((part) => /^([\w.[\]-]{1,64})=/.exec(part)?.[1])
    .filter((name) => name !== undefined)
    .map((name) => `${name}=removed`);
  return names.length > 0 ? `${page}?${names.join("&")}` : page;
}

const ADDRESS_FIELDS = new Set(["url", "from", "to", "Referer"]);

function withCleanAddresses<T extends Record<string, unknown>>(fields: T): T {
  return Object.fromEntries(
    Object.entries(fields).map(([name, value]) => [
      name,
      ADDRESS_FIELDS.has(name) && typeof value === "string"
        ? withoutValues(value)
        : value,
    ]),
  ) as T;
}

/** Labels of a clicked element: `button[aria-label="Delete ..."]`. */
const ELEMENT_LABEL = /\[(?:aria-label|title|alt)="[\s\S]*?"\](?=\[| > |$)/g;

/** What was logged can hold anything, so a step keeps only the errors in it. */
function describeLogged(logged: unknown): string | undefined {
  if (!Array.isArray(logged)) return undefined;
  const errors = logged
    .filter((item): item is Error => item instanceof Error)
    .map(
      (error) =>
        `${describeName(error.name)}: ${describeMessage(error.message)}`,
    );
  return errors.length > 0 ? errors.join(", ") : undefined;
}

/** Keeps typed text out of a step. Runs early: later the errors are gone. */
export function cleanStep(step: Breadcrumb): Breadcrumb {
  if (step.category === "console") {
    return {
      ...step,
      data: undefined,
      message: describeLogged(step.data?.arguments),
    };
  }
  return {
    ...step,
    ...(step.category?.startsWith("ui.") && {
      message: step.message?.replace(ELEMENT_LABEL, ""),
    }),
    ...(step.data && { data: withCleanAddresses(step.data) }),
  };
}

/** An address or an absolute path: `https://...`, `blob:https://...`, `/a.js`. */
const SCRIPT_PLACE = /^(?:(?:blob:)?[a-z][\w+.-]*:\/)?\/\S*$/i;

/**
 * Whether a step of a stack is a real one. Chromium repeats the message on top
 * of the stack, and Sentry takes a line of it such as "at Basma" or "paid 12/05"
 * for a step. A real step in a script has a line and a column.
 */
function isRealStep({ filename, colno }: StackFrame): boolean {
  if (filename === "<anonymous>" || filename === "[native code]") return true;
  return (
    filename !== undefined && colno !== undefined && SCRIPT_PLACE.test(filename)
  );
}

/**
 * Keeps typed text out of a report. Names, stacks and pages stay. So does a
 * message without an error: we write those for the report.
 */
export function cleanTypedText<T extends Event>(event: T): T {
  const { exception, request, extra } = event;
  return {
    ...event,
    ...(request && {
      request: {
        ...withCleanAddresses({ ...request }),
        ...(request.headers && {
          headers: withCleanAddresses(request.headers),
        }),
      },
    }),
    // Sentry's copies of a thrown object that is not an error, and of what a
    // listener or a timer was called with: an element comes with its label.
    ...(extra && {
      extra: { ...extra, __serialized__: undefined, arguments: undefined },
    }),
    ...(exception && {
      message: undefined,
      exception: {
        ...exception,
        values: exception.values?.map((value) => ({
          ...value,
          ...(value.type !== undefined && { type: describeName(value.type) }),
          value: describeMessage(value.value),
          ...(value.stacktrace && {
            stacktrace: {
              ...value.stacktrace,
              // A script written in the page has the page's address.
              frames: value.stacktrace.frames
                ?.filter(isRealStep)
                .map((frame) => ({
                  ...frame,
                  ...(frame.filename && {
                    filename: withoutValues(frame.filename),
                  }),
                })),
            },
          }),
        })),
      },
    }),
  };
}
