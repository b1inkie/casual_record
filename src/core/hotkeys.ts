export function validateHotkey(value: string): string | null {
  const parts = value.split("+"); const key = parts.pop() ?? "";
  if (parts.join("+") !== ["Ctrl", "Alt", "Shift"].filter(mod => parts.includes(mod)).join("+")) return "修饰键顺序或组合无效。";
  const functional = /^F([1-9]|1\d|2[0-4])$/.test(key);
  if (!functional && !/^[A-Z0-9]$/.test(key) && !["Space", "Left", "Up", "Right", "Down", "Home", "End", "PageUp", "PageDown", "Insert", "Delete"].includes(key)) return "请使用字母、数字、F1–F24 或导航键。";
  if (!functional && parts.length === 0) return "字母、数字及导航键需搭配 Ctrl、Alt 或 Shift。";
  if (["F12", "Alt+F4", "Ctrl+Alt+Delete"].includes(value)) return "此快捷键由系统保留，请更换组合。";
  return null;
}
export function shortcutFromKey(event: Pick<KeyboardEvent, "code" | "key" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey" | "isComposing">): string | null {
  if (event.isComposing || ["Control", "Alt", "Shift", "Meta"].includes(event.key)) return null;
  if (event.metaKey) throw new Error("不支持 Windows 键组合，请使用 Ctrl、Alt 或 Shift。");
  const key = /^Key[A-Z]$/.test(event.code) ? event.code.slice(3) : /^Digit\d$/.test(event.code) ? event.code.slice(5) : event.code === "Space" ? "Space" : event.key.startsWith("Arrow") ? event.key.slice(5) : event.key;
  const value = [event.ctrlKey && "Ctrl", event.altKey && "Alt", event.shiftKey && "Shift", key].filter(Boolean).join("+");
  const error = validateHotkey(value); if (error) throw new Error(error);
  return value;
}
export function displayHotkey(value: string): string { return value.split("+").join(" + "); }
