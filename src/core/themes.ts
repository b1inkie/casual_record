export const themes = [
  { id: "obsidian", name: "曜石黑", description: "原有的克制黑白", appearance: "dark" },
  { id: "paper", name: "雾白", description: "清爽柔和的浅色", appearance: "light" },
  { id: "dusk", name: "暮蓝", description: "冷静的蓝灰夜色", appearance: "dark" },
  { id: "sand", name: "暖砂", description: "温润的砂金色调", appearance: "dark" },
  { id: "apollo", name: "APOLLO · 太阳神", description: "曜黑金饰 · 太阳仪表细节", appearance: "dark" },
] as const;

export type ThemeId = typeof themes[number]["id"];
export const defaultTheme: ThemeId = "obsidian";
export const themeStorageKey = "casual-record.preview-theme";

export function isThemeId(value: unknown): value is ThemeId {
  return themes.some(theme => theme.id === value);
}
