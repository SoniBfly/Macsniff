import { escapeHtml } from "./components";
import type { AppState } from "./store";
import type { ReportRow, Verdict } from "./verdict";

const SERIAL_WARNING =
  "This report may include the Mac serial number and other identifiers. Treat it as personal data. Do not post it publicly or send it over untrusted channels.";

function reportCss(): string {
  return `
    :root { color-scheme: light; }
    * { box-sizing: border-box; }
    body {
      margin: 0;
      padding: 28px;
      color: #1f1a14;
      background: #fffdf8;
      font: 14px/1.4 -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
    }
    h1 { margin: 0 0 6px; font-size: 28px; }
    h2 { margin: 22px 0 8px; font-size: 18px; }
    p { margin: 0 0 10px; }
    .meta { color: #6b5d49; font-size: 13px; }
    .hero {
      display: flex; justify-content: space-between; gap: 16px; align-items: flex-start;
      margin-bottom: 14px; padding: 14px 16px; border: 2px solid #8aae6d; border-radius: 8px;
      background: #e4f1d9;
    }
    .hero.danger { background: #f8ded5; border-color: #ce6d60; }
    .hero.warn { background: #fff6d8; border-color: #d1a425; }
    .stamp {
      display: inline-block; padding: 4px 8px; border: 2px solid currentColor;
      border-radius: 4px; font-weight: 700; letter-spacing: 0.04em; white-space: nowrap;
    }
    .warning {
      margin: 12px 0 16px; padding: 10px 12px; color: #7a3b12;
      background: #fff1d6; border: 2px solid #d4a04a; border-radius: 6px;
    }
    table { width: 100%; border-collapse: collapse; background: #fff; border: 2px solid #c8b99b; }
    th, td { padding: 6px 8px; border-bottom: 1px solid #e5dcc9; text-align: left; vertical-align: top; }
    th { background: #e9dfc9; color: #6e5739; font-size: 12px; }
    tr.fail td { background: #fbe5df; color: #8d2c25; }
    tr.warn td { background: #fff5d6; }
    tr.odd td { background: #f7f1e4; }
    tr.fail.odd td { background: #f7d7d0; }
    tr.warn.odd td { background: #ffefc2; }
    ul { margin: 0; padding-left: 18px; }
    li { margin-bottom: 4px; }
    .footer { margin-top: 22px; color: #6b5d49; font-size: 12px; }
    @media print {
      body { padding: 0; background: white; }
      .hero, table, .warning { break-inside: avoid; }
    }
  `;
}

function heroClass(kind: Verdict["kind"]): string {
  if (kind === "walkAway") return "danger";
  if (kind === "looksGood") return "";
  return "warn";
}

function rowClass(status: ReportRow["status"], odd: boolean): string {
  const tone = status === "fail" ? "fail" : status === "pass" ? "" : "warn";
  return [tone, odd ? "odd" : ""].filter(Boolean).join(" ");
}

function collectLimitations(state: AppState): string[] {
  const items = new Set<string>();
  const push = (list?: string[] | null) => {
    for (const item of list ?? []) items.add(item);
  };
  push(state.hardware?.limitations);
  push(state.locks?.limitations);
  push(state.internals?.battery?.limitations);
  push(state.internals?.storage.limitations);
  push(state.internals?.memory?.limitations);
  push(state.memoryTest?.limitations);
  push(state.speedCheck?.limitations);
  push(state.manual?.limitations);
  for (const warning of state.internals?.warnings ?? []) items.add(warning);
  return Array.from(items);
}

function collectSources(state: AppState): string[] {
  const items = new Set<string>();
  const push = (list?: string[] | null) => {
    for (const item of list ?? []) items.add(item);
  };
  push(state.hardware?.sources);
  push(state.locks?.sources);
  push(state.internals?.battery?.sources);
  push(state.internals?.storage.sources);
  push(state.internals?.memory?.sources);
  push(state.manual?.sources);
  if (state.speedCheck) items.add(`speed check · ${state.speedCheck.telemetryMode}`);
  return Array.from(items);
}

function manualNotes(state: AppState): string[] {
  const notes: string[] = [];
  const manual = state.manual;
  if (!manual) return notes;
  if (manual.display.notes) notes.push(`Display: ${manual.display.notes}`);
  if (manual.keyboard.notes) notes.push(`Keyboard: ${manual.keyboard.notes}`);
  if (manual.trackpad.notes) notes.push(`Trackpad: ${manual.trackpad.notes}`);
  for (const port of manual.ports) {
    if (port.notes) notes.push(`${port.label}: ${port.notes}`);
  }
  for (const device of manual.devices) {
    if (device.detail) notes.push(`${device.label}: ${device.detail}`);
  }
  return notes;
}

function stressSummary(report: AppState["speedCheck"]): string {
  if (!report) return "Speed check: not run";
  const status = report.completed ? "completed" : "incomplete";
  return `Speed check: ${status} · ${report.elapsedMs} / ${report.requestedDurationMs} ms · ${report.telemetryMode} · CPU Δ ${report.cpuDegradationPercent?.toFixed(1) ?? "?"}%`;
}

export function buildReportHtml(state: AppState): string {
  const verdict = state.finalVerdict;
  const model = state.hardware?.facts.modelName ?? (state.promise.model || "Unknown model");
  const serial = state.hardware?.facts.systemSerial ?? (state.promise.serial || "Unavailable");
  const generated = new Date().toISOString();
  const rows = verdict.rows
    .map((row, index) => `<tr class="${rowClass(row.status, index % 2 === 1)}"><td>${escapeHtml(row.check)}</td><td>${escapeHtml(row.promised)}</td><td>${escapeHtml(row.found)}</td><td>${escapeHtml(row.statusLabel)}</td></tr>`)
    .join("");
  const sources = collectSources(state)
    .map((item) => `<li>${escapeHtml(item)}</li>`)
    .join("");
  const limitations = collectLimitations(state)
    .map((item) => `<li>${escapeHtml(item)}</li>`)
    .join("");
  const notes = manualNotes(state)
    .map((item) => `<li>${escapeHtml(item)}</li>`)
    .join("");

  return `<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <meta name="referrer" content="no-referrer" />
  <title>Macsniff inspection report</title>
  <style>${reportCss()}</style>
</head>
<body>
  <header class="hero ${heroClass(verdict.kind)}">
    <div>
      <div class="meta">${escapeHtml(verdict.eyebrow)}</div>
      <h1>${escapeHtml(verdict.headline)}</h1>
      <p>${escapeHtml(verdict.summary)}</p>
    </div>
    <div>
      <span class="stamp">${escapeHtml(verdict.stamp)}</span>
      <div class="meta" style="margin-top:8px;text-align:right">${verdict.score.score}%</div>
    </div>
  </header>

  <p class="meta">${escapeHtml(String(model))} · serial ${escapeHtml(String(serial))} · generated ${escapeHtml(generated)}</p>
  <div class="warning"><strong>Privacy:</strong> ${SERIAL_WARNING}</div>
  <p>${escapeHtml(verdict.explanation)}</p>

  <h2>Inspection table</h2>
  <table>
    <thead><tr><th>Check</th><th>Expected</th><th>Found</th><th>Status</th></tr></thead>
    <tbody>${rows}</tbody>
  </table>

  <h2>Speed check</h2>
  <ul>
    <li>${escapeHtml(stressSummary(state.speedCheck))}</li>
  </ul>

  ${notes ? `<h2>Manual observations</h2><ul>${notes}</ul>` : ""}

  <h2>Sources</h2>
  <ul>${sources || "<li>No sources recorded yet.</li>"}</ul>

  <h2>Limitations</h2>
  <ul>${limitations || "<li>No additional limitations recorded.</li>"}</ul>

  <p class="footer">Macsniff inspection report · offline · no network requests · score is a completeness heuristic, not a hardware diagnosis · Apple Silicon · macOS 13+</p>
</body>
</html>`;
}

export { SERIAL_WARNING };
