import fs from "node:fs";
import path from "node:path";
import { Resvg } from "@resvg/resvg-js";

const repoRoot = path.resolve(import.meta.dirname, "../../..");
const svgPath = path.join(repoRoot, "branding", "chronos.svg");
const outPng = path.join(repoRoot, "apps", "desktop", "src-tauri", "icons", "icon-source.png");

const svg = fs.readFileSync(svgPath, "utf8");
const resvg = new Resvg(svg, { fitTo: { mode: "width", value: 1024 } });
const pngData = resvg.render().asPng();
fs.mkdirSync(path.dirname(outPng), { recursive: true });
fs.writeFileSync(outPng, pngData);
console.log(`Generated ${outPng} (${pngData.length} bytes)`);
