// The blade-rs playground. Lints the template as you type, with blade-lint compiled
// to WebAssembly. Diagnostic `start`/`end` are UTF-16 offsets, the same units as
// JavaScript strings and textarea selections.

import init, { format, lint, tree, version } from "./pkg/blade_wasm.js";

const source = document.getElementById("source");
const backdrop = document.getElementById("backdrop");
const gutter = document.getElementById("gutter");
const problemsList = document.getElementById("problems");
const treeView = document.getElementById("tree");
const formattedView = document.getElementById("formatted");
const formatStatus = document.getElementById("format-status");
const applyFormat = document.getElementById("apply-format");
const summary = document.getElementById("summary");
const count = document.getElementById("count");
const tabs = [...document.querySelectorAll('[role="tab"]')];

let diagnostics = [];
let active = -1;
let tabTrapped = true;
let timer = 0;

try {
  await init();
  document.getElementById("version").textContent = `blade ${version()}`;
  source.value = await (await fetch("sample.blade.php")).text();
  update();
} catch (error) {
  const failure = document.createElement("p");
  failure.className = "failure";
  failure.textContent = `The playground couldn't load its WebAssembly module (${error.message}). Reload the page; if that doesn't help, try another browser.`;
  document.querySelector(".workspace").replaceWith(failure);
}

source.addEventListener("input", () => {
  clearTimeout(timer);
  timer = setTimeout(update, 150);
  renderBackdrop(); // keep the overlay aligned with the text while typing
});
source.addEventListener("scroll", syncScroll);

// Tab indents. Esc releases it, so keyboard users can still leave the editor.
source.addEventListener("keydown", (event) => {
  if (event.key === "Escape") {
    tabTrapped = false;
  } else if (event.key === "Tab" && tabTrapped && !event.shiftKey) {
    event.preventDefault();
    source.setRangeText("\t", source.selectionStart, source.selectionEnd, "end");
    source.dispatchEvent(new Event("input"));
  }
});
source.addEventListener("focus", () => { tabTrapped = true; });

function update() {
  const text = source.value;
  try {
    diagnostics = JSON.parse(lint(text));
    treeView.textContent = tree(text);
    showFormatted(JSON.parse(format(text)));
  } catch (error) {
    // Pathological input (thousands of nested blocks) can exhaust the stack.
    // Say so instead of leaving the previous results on screen.
    diagnostics = [];
    renderBackdrop();
    renderGutter();
    problemsList.replaceChildren();
    count.textContent = "";
    treeView.textContent = "";
    formattedView.textContent = "";
    formatStatus.textContent = "";
    applyFormat.hidden = true;
    summary.textContent = `Couldn't lint this template (${error.message}). It may be nested too deeply.`;
    return;
  }
  active = -1;
  renderBackdrop();
  renderGutter();
  renderProblems();
}

function renderBackdrop() {
  const text = source.value;
  // Marks may overlap (a block's error and a tag inside it); draw them in order and
  // skip any that start inside one already drawn.
  const marks = diagnostics
    .map((d, i) => ({ ...d, i, end: Math.max(d.end, d.start + 1) }))
    .sort((a, b) => a.start - b.start);
  let html = "";
  let at = 0;
  for (const m of marks) {
    if (m.start < at || m.start >= text.length) continue;
    const end = Math.min(m.end, text.length);
    html += escape(text.slice(at, m.start));
    const cls = m.i === active ? `${m.severity} active` : m.severity;
    html += `<mark class="${cls}">${escape(text.slice(m.start, end))}</mark>`;
    at = end;
  }
  // A trailing space keeps the last line's height when the text ends in a newline.
  backdrop.innerHTML = html + escape(text.slice(at)) + " ";
  syncScroll();
}

function renderGutter() {
  const lines = source.value.split("\n").length;
  const worst = new Map();
  for (const d of diagnostics) {
    if (worst.get(d.line) !== "error") worst.set(d.line, d.severity);
  }
  let html = "";
  for (let n = 1; n <= lines; n++) {
    const sev = worst.get(n);
    html += sev ? `<span class="${sev}">${n}</span>` : `<span>${n}</span>`;
  }
  gutter.innerHTML = html;
}

function renderProblems() {
  const errors = diagnostics.filter((d) => d.severity === "error").length;
  const warnings = diagnostics.length - errors;
  count.textContent = diagnostics.length;
  summary.textContent = diagnostics.length === 0
    ? "No problems found."
    : [plural(errors, "error"), plural(warnings, "warning")].filter(Boolean).join(" and ");

  problemsList.replaceChildren();
  if (diagnostics.length === 0) {
    const empty = document.createElement("li");
    empty.className = "empty";
    empty.textContent = "No problems found. Try removing an @endif.";
    problemsList.append(empty);
    return;
  }
  diagnostics.forEach((d, i) => {
    const item = document.createElement("li");
    const button = document.createElement("button");
    button.type = "button";
    button.className = d.severity;
    button.innerHTML = `
      <span class="where">${d.line}:${d.column}</span>
      <span class="rule"><span class="severity">${d.severity}</span> ${escape(d.rule)}</span>
      <span class="message">${escape(d.message)}</span>`;
    button.addEventListener("click", () => reveal(i));
    item.append(button);
    problemsList.append(item);
  });
}

// Select the problem's text in the editor and scroll it into view.
function reveal(i) {
  const d = diagnostics[i];
  active = i;
  renderBackdrop();
  source.focus();
  source.setSelectionRange(d.start, Math.max(d.end, d.start + 1));
  const lineHeight = parseFloat(getComputedStyle(source).lineHeight);
  const top = (d.line - 1) * lineHeight;
  if (top < source.scrollTop || top > source.scrollTop + source.clientHeight - 2 * lineHeight) {
    source.scrollTop = Math.max(0, top - source.clientHeight / 3);
  }
  syncScroll();
}

function syncScroll() {
  backdrop.scrollTop = source.scrollTop;
  backdrop.scrollLeft = source.scrollLeft;
  gutter.scrollTop = source.scrollTop;
}

// Tabs: click or arrow keys switch between Problems and Syntax tree.
tabs.forEach((tab, i) => {
  tab.addEventListener("click", () => select(i));
  tab.addEventListener("keydown", (event) => {
    if (event.key === "ArrowRight" || event.key === "ArrowLeft") {
      const next = (i + (event.key === "ArrowRight" ? 1 : tabs.length - 1)) % tabs.length;
      select(next);
      tabs[next].focus();
    }
  });
});

function select(index) {
  tabs.forEach((tab, i) => {
    const selected = i === index;
    tab.setAttribute("aria-selected", String(selected));
    tab.tabIndex = selected ? 0 : -1;
    document.getElementById(tab.getAttribute("aria-controls")).hidden = !selected;
  });
}

function plural(n, word) {
  if (n === 0) return "";
  return `${n} ${word}${n === 1 ? "" : "s"}`;
}

function escape(text) {
  return text.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
}

// The Formatted tab: what `blade fmt` would write.
function showFormatted(result) {
  formattedView.textContent = result.output;
  formatStatus.textContent = {
    formatted: "This is what blade fmt would write.",
    unchanged: "Already formatted.",
    skipped: `Not formatted: ${result.reason}.`,
  }[result.status];
  applyFormat.hidden = result.status !== "formatted";
}

applyFormat.addEventListener("click", () => {
  source.value = formattedView.textContent;
  update();
  source.focus();
});
