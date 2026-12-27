#!/usr/bin/env node
// Validates Demantoid website documentation:
// 1. JS syntax & loading for all EN/ES block0..7, guide, stdlib, stdlib-api, highlighter.
// 2. 100% structural EN/ES parity (parts, chapters, slugs, sections, quizzes).
// 3. Zero broken internal #guide/<slug> links or CLI chapterSlug references.
// 4. Optional (--check-dm): runs `dm check` / `dm verify` on standalone `.dm` snippets.

import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import os from "node:os";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const WEBSITE_DIR = path.resolve(__dirname, "..");
const REPO_ROOT = path.resolve(WEBSITE_DIR, "..");
const CHECK_DM = process.argv.includes("--check-dm");

const errors = [];
const warnings = [];

function loadIntoContext(ctx, relPath) {
  const abs = path.join(WEBSITE_DIR, relPath);
  if (!fs.existsSync(abs)) {
    errors.push(`Missing file: ${relPath}`);
    return;
  }
  const src = fs.readFileSync(abs, "utf8");
  try {
    vm.runInContext(src, ctx, { filename: relPath });
  } catch (err) {
    errors.push(`JS error in ${relPath}: ${err.message}`);
  }
}

const sandbox = { window: {}, globalThis: {} };
sandbox.window = sandbox;
sandbox.globalThis = sandbox;
const ctx = vm.createContext(sandbox);

loadIntoContext(ctx, "highlighter.js");
loadIntoContext(ctx, "data/stdlib-api.js");

for (const lang of ["en", "es"]) {
  for (let i = 0; i <= 7; i++) {
    loadIntoContext(ctx, `data/${lang}/block${i}.js`);
  }
  loadIntoContext(ctx, `data/${lang}/guide.js`);
  loadIntoContext(ctx, `data/${lang}/stdlib.js`);
}

if (errors.length) {
  console.error("Load errors:\n" + errors.map((e) => "  - " + e).join("\n"));
  process.exit(1);
}

const enGuide = sandbox.DEMANTOID_I18N?.en?.guide;
const esGuide = sandbox.DEMANTOID_I18N?.es?.guide;
const enStd = sandbox.DEMANTOID_I18N?.en?.stdlib;
const esStd = sandbox.DEMANTOID_I18N?.es?.stdlib;

if (!enGuide || !esGuide) {
  console.error("Missing DEMANTOID_I18N.{en,es}.guide");
  process.exit(1);
}

// 1. Check parts & chapters parity
if (enGuide.parts.length !== esGuide.parts.length) {
  errors.push(`Parts count mismatch: EN=${enGuide.parts.length}, ES=${esGuide.parts.length}`);
}
if (enGuide.chapters.length !== esGuide.chapters.length) {
  errors.push(`Chapters count mismatch: EN=${enGuide.chapters.length}, ES=${esGuide.chapters.length}`);
}

const validSlugs = new Set(enGuide.chapters.map((c) => c.slug));
const validPartIds = new Set(enGuide.parts.map((p) => p.id));

const minCh = Math.min(enGuide.chapters.length, esGuide.chapters.length);
for (let i = 0; i < minCh; i++) {
  const ec = enGuide.chapters[i];
  const sc = esGuide.chapters[i];
  if (ec.slug !== sc.slug) {
    errors.push(`Chapter #${i + 1} slug mismatch: EN=${ec.slug} vs ES=${sc.slug}`);
  }
  if (ec.part !== sc.part) {
    errors.push(`Chapter ${ec.slug} part mismatch: EN=${ec.part} vs ES=${sc.part}`);
  }
  if (!validPartIds.has(ec.part)) {
    errors.push(`Chapter ${ec.slug} references unknown part: ${ec.part}`);
  }
  const eSecs = ec.sections || [];
  const sSecs = sc.sections || [];
  if (eSecs.length !== sSecs.length) {
    errors.push(`Chapter ${ec.slug} section count mismatch: EN=${eSecs.length} vs ES=${sSecs.length}`);
  } else {
    for (let j = 0; j < eSecs.length; j++) {
      if (eSecs[j].id !== sSecs[j].id) {
        errors.push(`Chapter ${ec.slug} section #${j + 1} id mismatch: EN=${eSecs[j].id} vs ES=${sSecs[j].id}`);
      }
    }
  }
  const eQuiz = ec.quiz || [];
  const sQuiz = sc.quiz || [];
  if (eQuiz.length !== sQuiz.length) {
    warnings.push(`Chapter ${ec.slug} quiz count mismatch: EN=${eQuiz.length} vs ES=${sQuiz.length}`);
  }
}

// 2. Check internal #guide/ links & CLI chapterSlug references
const linkRe = /#guide\/([a-z0-9-]+)/g;
function scanTextForLinks(text, where) {
  if (typeof text !== "string") return;
  let m;
  while ((m = linkRe.exec(text)) !== null) {
    if (!validSlugs.has(m[1])) {
      errors.push(`Broken #guide/${m[1]} link in ${where}`);
    }
  }
}

function scanBlocks(blocks, where) {
  for (const b of blocks || []) {
    if (!b) continue;
    scanTextForLinks(b.text, where);
    scanTextForLinks(b.caption, where);
    scanTextForLinks(b.why, where);
    scanTextForLinks(b.when, where);
    scanTextForLinks(b.how, where);
    if (Array.isArray(b.items)) b.items.forEach((it) => scanTextForLinks(it, where));
    if (Array.isArray(b.rows)) b.rows.forEach((r) => (r || []).forEach((c) => scanTextForLinks(c, where)));
    if (Array.isArray(b.tabs)) b.tabs.forEach((t) => {
      scanTextForLinks(t.intro, where);
      scanTextForLinks(t.caption, where);
    });
    if (Array.isArray(b.cases)) {
      scanTextForLinks(b.subtitle, where);
      b.cases.forEach((c) => {
        scanTextForLinks(c.intro, where);
        scanTextForLinks(c.explanation, where);
      });
    }
  }
}

for (const [lang, guide] of [["en", enGuide], ["es", esGuide]]) {
  for (const c of guide.cliCommands || []) {
    if (c.chapterSlug && !validSlugs.has(c.chapterSlug)) {
      errors.push(`CLI command ${c.cmd} (${lang}) points to unknown chapterSlug: ${c.chapterSlug}`);
    }
  }
  for (const ch of guide.chapters || []) {
    scanTextForLinks(ch.summary, `${lang}:${ch.slug}:summary`);
    for (const sec of ch.sections || []) {
      scanBlocks(sec.blocks, `${lang}:${ch.slug}#${sec.id}`);
    }
  }
}

// 3. Optional doctest with `dm check` / `dm verify`
let dmChecked = 0;
let dmVerified = 0;
if (CHECK_DM) {
  const dmBin = [
    path.join(REPO_ROOT, "target/release/dm"),
    path.join(REPO_ROOT, "target/debug/dm")
  ].find((p) => fs.existsSync(p));

  if (!dmBin) {
    errors.push("Cannot run --check-dm: no target/{release,debug}/dm binary found");
  } else {
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "dm-doctest-"));
    try {
      for (const ch of enGuide.chapters) {
        for (const sec of ch.sections || []) {
          const allCodeBlocks = [];
          for (const b of sec.blocks || []) {
            if (b?.type === "code" && (b.lang || "dm") === "dm") allCodeBlocks.push(b);
            if (b?.type === "tabs") {
              for (const t of b.tabs || []) {
                if ((t.lang || "dm") === "dm" && t.code) allCodeBlocks.push(t);
              }
            }
          }
          allCodeBlocks.forEach((b, idx) => {
            if (!b.doctest && !b.verify) return;
            const file = path.join(tmpDir, `${ch.slug}_${sec.id}_${idx}.dm`);
            fs.writeFileSync(file, b.code, "utf8");
            try {
              execFileSync(dmBin, ["check", file], { cwd: REPO_ROOT, stdio: "pipe" });
              dmChecked++;
              if (b.verify) {
                execFileSync(dmBin, ["verify", file], { cwd: REPO_ROOT, stdio: "pipe" });
                dmVerified++;
              }
            } catch (e) {
              const stderr = e.stderr ? e.stderr.toString("utf8") : e.message;
              errors.push(`Doctest failed for ${ch.slug}#${sec.id}[${idx}]:\n${stderr.trim()}`);
            }
          });
        }
      }
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  }
}

console.log(
  `Validated Demantoid docs: ${enGuide.parts.length} blocks, ${enGuide.chapters.length} chapters (EN+ES), ` +
    `${(enStd?.modules || []).length} std/ modules` +
    (CHECK_DM ? `, ${dmChecked} dm-checked / ${dmVerified} dm-verified snippets` : "")
);
if (warnings.length) {
  console.warn("Warnings:\n" + warnings.map((w) => "  - " + w).join("\n"));
}
if (errors.length) {
  console.error("Errors:\n" + errors.map((e) => "  - " + e).join("\n"));
  process.exit(1);
}
console.log("ALL DOC CHECKS PASSED!");
