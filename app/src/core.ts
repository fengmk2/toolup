// What the core hands over as JSON (`crates/toolup-core`: `catalog.rs`, `scan.rs`).
import { Toolup } from "toolup-native";

export type Platform = "macos" | "linux" | "windows";

export type Source =
  | "script"
  | "direct"
  | "homebrew"
  | "winget"
  | "scoop"
  | "npm"
  | "cargo"
  | "uv"
  | "manager"
  | "system"
  | "unknown";

export type Standing = "recommended" | "other-source" | "read-only";

/** A text of the catalog, in the app's two languages. */
export type Text2 = { en: string; zh: string };

export type Recipe = {
  platforms: Platform[];
  reason: Text2;
  docs: string;
  requires: string[];
  /** `source` is "unsupported" or "needsnewerapp" when the recipe installs nothing here. */
  method: { source: string; package?: string };
};

export type Tool = {
  id: string;
  name: string;
  description: Text2;
  homepage: string;
  category: string;
  bins: string[];
  recipes: Recipe[];
};

export type Instance = {
  source: Source;
  /** The version manager's name when `source` is "manager". */
  manager: string | null;
  package: string | null;
  version: string | null;
  bin: string;
  /** Where PATH finds it. `null` for a package that is installed and not on PATH. */
  path: string | null;
  real_path: string | null;
  active: boolean;
  standing: Standing;
};

export type ToolReport = {
  id: string;
  name: string;
  category: string;
  /** The source of the catalog's recipe on this platform, `null` without one. */
  recipe_source: Source | null;
  instances: Instance[];
};

export type OtherPackage = { source: Source; name: string; version: string | null; bins: string[] };

export type Report = {
  platform: Platform;
  /** The user's home directory. */
  home: string;
  tools: ToolReport[];
  others: OtherPackage[];
  elapsed_ms: number;
};

export type Scan = { report: Report; catalog: Map<string, Tool> };

/** Scans this machine and reads the catalog. */
export async function scan(): Promise<Scan> {
  const report: Report = JSON.parse(await Toolup.scan());
  const tools: Tool[] = JSON.parse(await Toolup.catalog());
  return { report, catalog: new Map(tools.map((tool) => [tool.id, tool])) };
}

/** The installation that stands for the tool in the table: the one PATH resolves to, else the first. */
export function leading(tool: ToolReport): Instance {
  return tool.instances.find((instance) => instance.active) ?? tool.instances[0];
}

/**
 * An installation from a source Toolup manages that is not the recipe's. A tool without a recipe
 * on this platform has no recommended source to differ from.
 */
export function fromOtherSource(tool: ToolReport, instance: Instance): boolean {
  return instance.standing === "other-source" && tool.recipe_source !== null;
}
