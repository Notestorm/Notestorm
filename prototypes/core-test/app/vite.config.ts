import fs from "node:fs";
import path from "node:path";
import { defineConfig, type Plugin } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

const testStorm = path.resolve(__dirname, "../testdata/storm-5000");
const resultsDir = path.resolve(__dirname, "../results");

// Dev-server helpers for the browser benchmark (bench.html):
//   /test-storm/...      serves the generated test Storm, plus files.txt listing it
//   POST /bench-results  saves a benchmark run into ../results/
function benchHelpers(): Plugin {
  return {
    name: "notestorm-bench-helpers",
    configureServer(server) {
      server.middlewares.use("/test-storm/", (req, res) => {
        const rel = decodeURIComponent((req.url ?? "/").split("?")[0]).replace(/^\/+/, "");
        if (rel === "files.txt") {
          const files: string[] = [];
          const walk = (dir: string, prefix: string) => {
            for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
              const p = prefix ? `${prefix}/${entry.name}` : entry.name;
              if (entry.isDirectory()) walk(path.join(dir, entry.name), p);
              else files.push(p);
            }
          };
          walk(testStorm, "");
          res.end(files.join("\n"));
          return;
        }
        const file = path.join(testStorm, rel);
        if (!file.startsWith(testStorm) || !fs.existsSync(file)) {
          res.statusCode = 404;
          res.end();
          return;
        }
        res.end(fs.readFileSync(file));
      });
      // Progress lines from the benchmark page, printed in the dev server's log.
      server.middlewares.use("/bench-log", (req, res) => {
        let body = "";
        req.on("data", (chunk) => (body += chunk));
        req.on("end", () => {
          console.log(`[bench] ${body}`);
          res.end("ok");
        });
      });
      server.middlewares.use("/bench-results", (req, res) => {
        let body = "";
        req.on("data", (chunk) => (body += chunk));
        req.on("end", () => {
          const data = JSON.parse(body);
          const ua: string = data.report?.browser ?? data.browser ?? "";
          const name = /Firefox\//.test(ua) ? "firefox" : /Chrome\//.test(ua) ? "chrome" : "other";
          fs.mkdirSync(resultsDir, { recursive: true });
          if (data.error) {
            fs.writeFileSync(path.join(resultsDir, `web-${name}.error.txt`), data.error + "\n");
          } else {
            fs.writeFileSync(path.join(resultsDir, `web-${name}.json`), JSON.stringify(data.report, null, 2) + "\n");
            fs.writeFileSync(path.join(resultsDir, `web-${name}-results.raw`), data.results);
          }
          res.end("ok");
        });
      });
    },
  };
}

// Tauri expects the dev server on a fixed port (see src-tauri/tauri.conf.json).
export default defineConfig({
  plugins: [svelte(), benchHelpers()],
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  worker: { format: "es" },
});
