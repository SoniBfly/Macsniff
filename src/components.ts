export type Tone = "done" | "active" | "todo" | "warn" | "fail";
export type ButtonTone = "primary" | "secondary" | "ghost" | "danger";

interface ButtonOptions {
  label: string;
  nav?: string;
  action?: string;
  tone?: ButtonTone;
  type?: "button" | "submit";
  form?: string;
  className?: string;
  disabled?: boolean;
}

export function Button({
  label,
  nav,
  action,
  tone = "primary",
  type = "button",
  form,
  className = "",
  disabled = false,
}: ButtonOptions): string {
  return `<button class="button button--${tone} ${className}" type="${type}" ${nav ? `data-nav="${nav}"` : ""} ${action ? `data-action="${action}"` : ""} ${form ? `form="${form}"` : ""} ${disabled ? "disabled" : ""}>${label}</button>`;
}

export function Checkbox(tone: Tone): string {
  const marks: Record<Tone, string> = {
    done: "✓",
    active: "···",
    todo: "",
    warn: "!",
    fail: "×",
  };
  return `<span class="checkbox checkbox--${tone}" aria-label="${tone}">${marks[tone]}</span>`;
}

export function QuestRow(
  name: string,
  result: string,
  tone: Tone,
  nav: string,
): string {
  return `<button class="quest-row quest-row--${tone}" data-nav="${nav}">${Checkbox(tone)}<span class="quest-row__name">${name}</span><span class="quest-row__result">${result}</span><span class="quest-row__arrow">›</span></button>`;
}

export function TableRow(
  cells: string[],
  tone: Tone = "done",
  odd = false,
): string {
  return `<tr class="table-row table-row--${tone}${odd ? " table-row--odd" : ""}">${cells.map((cell, index) => `<td>${index === cells.length - 1 ? `<span class="table-status">${Checkbox(tone)}${cell}</span>` : cell}</td>`).join("")}</tr>`;
}

export function Chip(
  label: string,
  selected = false,
  action = "",
  data: Record<string, string> = {},
  disabled = false,
): string {
  const attrs = Object.entries(data)
    .map(([key, value]) => `data-${key}="${escapeHtml(value)}"`)
    .join(" ");
  return `<button class="chip${selected ? " chip--selected" : ""}" data-action="${action}" ${attrs} type="button" ${disabled ? "disabled" : ""}>${label}</button>`;
}

export function Key(
  label: string,
  tone: "idle" | "pressed" | "current" | "missing" = "idle",
  wide = false,
  code = "",
): string {
  const codeAttr = code ? ` data-key-code="${escapeHtml(code)}"` : "";
  return `<span class="key key--${tone}${wide ? " key--wide" : ""}"${codeAttr}>${escapeHtml(label)}</span>`;
}

export function Pip(tone: "green" | "yellow" | "off"): string {
  return `<span class="pip pip--${tone}" aria-hidden="true"></span>`;
}

export function Stamp(label: string, tone: "success" | "warn" | "danger"): string {
  return `<span class="stamp stamp--${tone}">${label}</span>`;
}

export function escapeHtml(value: string): string {
  return value.replace(/[&<>"']/g, (character) => {
    const entities: Record<string, string> = {
      "&": "&amp;",
      "<": "&lt;",
      ">": "&gt;",
      '"': "&quot;",
      "'": "&#39;",
    };
    return entities[character];
  });
}

export interface FieldOptions {
  label: string;
  name: string;
  value: string;
  options?: string[];
  placeholder?: string;
  type?: string;
}

export function Field({ label, name, value, options, placeholder = "", type = "text" }: FieldOptions): string {
  const choices = options && value && !options.includes(value) ? [value, ...options] : options;
  const input = choices
    ? `<select id="${name}" name="${name}">${choices.map((option) => `<option value="${escapeHtml(option)}"${option === value ? " selected" : ""}>${escapeHtml(option)}</option>`).join("")}</select>`
    : `<input id="${name}" name="${name}" type="${type}" value="${escapeHtml(value)}" placeholder="${escapeHtml(placeholder)}" autocomplete="off" />`;
  return `<label class="field" for="${name}"><span class="field__label">${label}</span><span class="field__control">${input}</span></label>`;
}

export function Panel(title: string, content: string, className = ""): string {
  return `<section class="panel ${className}">${title ? `<h2 class="panel__title">${title}</h2>` : ""}${content}</section>`;
}

export function SpeechBubble(sound: string, message: string): string {
  return `<div class="speech-bubble"><span class="speech-bubble__sound">${sound}</span><strong>${message}</strong><span class="speech-bubble__tail"></span></div>`;
}

export function Tip(message: string): string {
  return `<div class="tip"><span class="tip__mark">!</span><span>${message}</span></div>`;
}

export function BottomBar(message: string, ...actions: string[]): string {
  // Callers pass left→right; keep Next / primary last so it stays on the right.
  const ordered = actions.filter(Boolean);
  return `<footer class="bottom-bar"><div class="bottom-bar__message"><img src="/assets/shield-check.png" alt="" /><span>${message}</span></div><div class="bottom-bar__actions">${ordered.join("")}</div></footer>`;
}

export function Detective(pose = "search", bubble = ""): string {
  return `<aside class="detective">${bubble}<img class="detective__image detective__image--${pose}" src="/assets/detective-${pose}.png" alt="Pixel dog detective inspecting a MacBook" /></aside>`;
}

export function WindowShell(title: string, content: string, bottom = ""): string {
  return `<main class="window"><img class="window__backdrop" src="/assets/window-backdrop.png" alt="" /><div class="window__body"><header class="title-bar"><div class="window-controls" aria-hidden="true"><i></i><i></i><i></i></div><span class="title-bar__title">macsniff <span>·</span> ${title}</span><div class="title-bar__actions"><button data-action="help" aria-label="Help">?</button><button data-action="settings" aria-label="About">i</button></div></header><div class="window__content">${content}</div>${bottom}</div></main>`;
}

export function ReportTable(rows: string): string {
  return `<div class="table-wrap"><table class="report-table"><thead><tr><th>Check</th><th>Expected</th><th>Found</th><th>Status</th></tr></thead><tbody>${rows}</tbody></table></div>`;
}
