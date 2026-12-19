// Generates the test Storm: a folder of Markdown notes with links between them.
//
//   node testdata/generate-storm.mjs                  5,000 notes into testdata/storm-5000
//   node testdata/generate-storm.mjs 20000 /tmp/big   20,000 notes into /tmp/big
//
// The output is the same every time (it uses a fixed random seed), so both
// cores are always measured on identical files. The folder is not committed
// to git: run this script to make it.
//
// SPDX-License-Identifier: Apache-2.0

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const noteCount = Number(process.argv[2] ?? 5000);
const outDir = path.resolve(process.argv[3] ?? path.join(here, `storm-${noteCount}`));

// ---- A small, repeatable random number generator (mulberry32) ----------
let seed = 20261218;
function random() {
  seed = (seed + 0x6d2b79f5) | 0;
  let t = seed;
  t = Math.imul(t ^ (t >>> 15), t | 1);
  t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
}
const pick = (list) => list[Math.floor(random() * list.length)];
const between = (lo, hi) => lo + Math.floor(random() * (hi - lo + 1));

// ---- Words ----------------------------------------------------------------
// Real words so searches look natural, plus made-up words for a long tail.
const common = `the a and of to in is it that for on with as was be at by this from or
have an but not are they which you one all were we when there can been has more
if will would their what so up out about who them some could into than then its
time only new other like just over also any these first after use two how our
work well way even because most day very make made people year know take good
find still back give thing many think help place long same look great small
garden water rocket plan note idea book project meeting coffee travel river
music forest light stone market winter summer bread recipe soil seed tomato
paper letter story family friend city train bridge ocean island mountain field
design code system storm cloud server sync file folder link search index graph
budget invoice client launch review draft chapter lesson course exam research
health sleep exercise running walk bike garden harvest kitchen dinner lunch
morning evening weekend holiday birthday gift photo camera film song guitar
piano poem essay question answer problem solution reason result change
history science math physics biology chemistry language english spanish
café crème résumé naïve über straße 東京 日本語`.split(/\s+/).filter(Boolean);

const syllables = ["ka", "lo", "mi", "ra", "ten", "vor", "sel", "un", "dra", "pe", "zu", "fin",
  "gor", "ish", "ma", "tu", "bel", "cor", "dan", "ey", "qua", "rix", "sho", "ver"];
const madeUp = [];
for (let i = 0; i < 3000; i++) {
  const n = between(2, 4);
  let w = "";
  for (let j = 0; j < n; j++) w += pick(syllables);
  madeUp.push(w);
}
const vocabulary = [...common, ...madeUp];

// Zipf-like choice: early words are much more common than late ones,
// like in real writing.
function word() {
  const r = random();
  return vocabulary[Math.floor(vocabulary.length * r * r * r)];
}

function sentence() {
  const n = between(6, 16);
  const words = [];
  for (let i = 0; i < n; i++) words.push(word());
  words[0] = words[0][0].toUpperCase() + words[0].slice(1);
  return words.join(" ") + ".";
}

// ---- Folders and note names ----------------------------------------------
const areas = ["Projects", "Areas", "Resources", "Archive", "Journal", "People", "Reading", "Work", "Home", "Ideas"];
const folders = [];
for (const area of areas) {
  folders.push(area);
  for (let i = 1; i <= 4; i++) folders.push(`${area}/${pick(common)} ${i}`);
}

const titleWords = common.filter((w) => w.length > 3 && /^[a-z]+$/.test(w));
const notes = [];
const usedNames = new Set();
for (let i = 0; i < noteCount; i++) {
  let name;
  do {
    const a = pick(titleWords);
    const b = pick(titleWords);
    name = `${a[0].toUpperCase()}${a.slice(1)} ${b} ${String(i).padStart(4, "0")}`;
  } while (usedNames.has(name.toLowerCase()));
  usedNames.add(name.toLowerCase());
  notes.push({ name, folder: pick(folders) });
}

// Relative path from one folder to a file, for Markdown links.
function relative(fromFolder, toPath) {
  return path.posix.relative(fromFolder, toPath);
}

// ---- One link ---------------------------------------------------------------
function link(from) {
  const r = random();
  if (r < 0.05) {
    return `[[Missing note ${between(1, 999)}]]`; // broken on purpose
  }
  const to = pick(notes);
  if (r < 0.55) return `[[${to.name}]]`;
  if (r < 0.65) return `[[${to.name}|${word()} ${word()}]]`;
  if (r < 0.72) return `[[${to.name}#${pick(titleWords)}]]`;
  if (r < 0.75) return `[[${to.folder}/${to.name}]]`;
  // Markdown link with a relative path; spaces become %20.
  const rel = relative(from.folder, `${to.folder}/${to.name}.md`).replaceAll(" ", "%20");
  return `[${word()} ${word()}](${rel})`;
}

// ---- Write the notes --------------------------------------------------------
fs.rmSync(outDir, { recursive: true, force: true });
fs.mkdirSync(path.join(outDir, ".notestorm"), { recursive: true });
fs.writeFileSync(
  path.join(outDir, ".notestorm", "manifest.json"),
  JSON.stringify({ name: `Test Storm (${noteCount} notes)`, version: 1 }, null, 2) + "\n",
);
for (const f of folders) fs.mkdirSync(path.join(outDir, f), { recursive: true });

let totalBytes = 0;
for (const note of notes) {
  const parts = [`# ${note.name}`, ""];
  const paragraphs = between(3, 8);
  let linksLeft = between(2, 6); // about 4 links per note on average
  for (let p = 0; p < paragraphs; p++) {
    const sentences = [];
    const count = between(2, 6);
    for (let s = 0; s < count; s++) {
      let text = sentence();
      if (linksLeft > 0 && random() < 0.45) {
        text += ` See ${link(note)}.`;
        linksLeft--;
      }
      sentences.push(text);
    }
    parts.push(sentences.join(" "), "");
  }
  while (linksLeft-- > 0) parts.push(`- Related: ${link(note)}`);
  if (random() < 0.1) parts.push("", "```", "[[Not a link]] because it is inside code", "```");
  if (random() < 0.05) parts.push("", `![diagram](images/${pick(titleWords)}.png)`);
  const text = parts.join("\n") + "\n";
  totalBytes += Buffer.byteLength(text);
  fs.writeFileSync(path.join(outDir, note.folder, `${note.name}.md`), text);
}

// ---- Queries for the benchmark ------------------------------------------------
// Two-word queries made of words that really occur, so searches find something.
const queries = [];
for (let i = 0; i < 200; i++) {
  const a = pick(common.slice(40, 200));
  const b = pick(common.slice(40, 200));
  queries.push(`${a} ${b}`);
}
fs.writeFileSync(path.join(outDir, ".notestorm", "queries.txt"), queries.join("\n") + "\n");

console.log(`Wrote ${notes.length} notes (${(totalBytes / 1e6).toFixed(1)} MB) in ${folders.length} folders to ${outDir}`);
