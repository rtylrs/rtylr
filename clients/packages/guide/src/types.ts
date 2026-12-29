export interface GuideTopic {
  title: string;
  summary: string;
  body: string;
}

export type GuideModuleText = Record<string, GuideTopic>;

export type GuideLoader = (language: string, module: string) => Promise<GuideModuleText>;

export interface GuideContextValue {
  enabled: boolean;
  showUnreleased?: boolean;
  dismissed: ReadonlySet<string>;
  /** The header Help button is on: dismissed markers show too. */
  revealAll: boolean;
  language: string;
  dismiss(id: string): void;
  restore(id: string): void;
  /** Defaults to `loadGuideModule`. */
  load?: GuideLoader;
}
