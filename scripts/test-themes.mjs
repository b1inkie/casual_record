// Reuse the existing isolated-browser/CDP setup without starting another dev server.
import { readFile } from "node:fs/promises";

const source = await readFile(new URL("./test-settings.mjs", import.meta.url), "utf8");
const scenario = await readFile(new URL("./theme-scenario.mjs.txt", import.meta.url), "utf8");
const start = source.indexOf("  await openSettings();\n");
const end = source.indexOf("  assert.equal(report.pageErrors.length");
if (start < 0 || end < start) throw new Error("Settings test harness boundaries changed; update the theme test adapter.");
const test = (source.slice(0, start) + scenario + source.slice(end))
  .replace('new URL("../", import.meta.url)', `new URL(${JSON.stringify(new URL("../", import.meta.url).href)})`)
  .replaceAll("parameters-ui-result.json", "themes-result.json");
await import(`data:text/javascript;base64,${Buffer.from(test).toString("base64")}`);
