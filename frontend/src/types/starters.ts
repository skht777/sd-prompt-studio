import type { SlotAxis } from "./slots";

// 種が触ってよい 6 軸(starters spec §1 の不変条件)
export const STARTER_AXES = [
  "subject",
  "expression",
  "activity",
  "framing",
  "location",
  "time_weather",
] as const satisfies readonly SlotAxis[];

export type StarterAxis = (typeof STARTER_AXES)[number];

export interface StarterTag {
  name: string;
  ja: string | null;
  ja_source: string | null;
}

export interface Starter {
  id: string;
  label: string;
  icon: string;
  cluster: string;
  slots: Partial<Record<StarterAxis, StarterTag[]>>;
}
