import type { TelemetrySample } from "./types";

const WIDTH = 600;
const HEIGHT = 150;
const PAD_TOP = 12;
const PAD_BOTTOM = 8;

export type ChartKind = "throughput" | "thermal" | "temperature" | "clock";

function thermalRank(state: string): number {
  const value = state.toLowerCase();
  if (value.includes("critical") || value.includes("serious")) return 3;
  if (value.includes("fair") || value.includes("elevated")) return 2;
  if (value.includes("nominal") || value.includes("normal")) return 0;
  return 1;
}

function valuesFor(kind: ChartKind, samples: TelemetrySample[]): Array<number | null> {
  switch (kind) {
    case "throughput":
      return samples.map((sample) => sample.cpuScore);
    case "thermal":
      return samples.map((sample) => thermalRank(sample.thermalState));
    case "temperature":
      return samples.map((sample) => sample.cpuTemperatureC);
    case "clock":
      return samples.map((sample) => sample.cpuFrequencyGhz);
  }
}

function hasReal(kind: ChartKind, samples: TelemetrySample[]): boolean {
  return valuesFor(kind, samples).some((value) => value !== null && value !== undefined);
}

export function pickCharts(samples: TelemetrySample[]): [ChartKind, ChartKind] {
  const left: ChartKind = hasReal("temperature", samples) ? "temperature" : "throughput";
  const right: ChartKind = hasReal("clock", samples) ? "clock" : "thermal";
  return [left, right];
}

export function chartTitle(kind: ChartKind): string {
  switch (kind) {
    case "throughput":
      return "CPU throughput";
    case "thermal":
      return "Thermal pressure";
    case "temperature":
      return "Temperature";
    case "clock":
      return "Clock speed";
  }
}

export function chartUnit(kind: ChartKind, samples: TelemetrySample[]): string {
  const values = valuesFor(kind, samples).filter((value): value is number => value !== null);
  if (values.length === 0) {
    switch (kind) {
      case "temperature":
        return "N/A";
      case "clock":
        return "N/A";
      case "thermal":
        return samples.at(-1)?.thermalState ?? "—";
      default:
        return "—";
    }
  }
  const last = values[values.length - 1] ?? 0;
  switch (kind) {
    case "throughput":
      return last.toFixed(0);
    case "thermal":
      return samples.at(-1)?.thermalState ?? String(last);
    case "temperature":
      return `${last.toFixed(1)} °C`;
    case "clock":
      return `${last.toFixed(2)} GHz`;
  }
}

export function chartPolyline(kind: ChartKind, samples: TelemetrySample[]): string {
  const values = valuesFor(kind, samples);
  const numeric = values
    .map((value, index) => ({ index, value }))
    .filter((item): item is { index: number; value: number } => item.value !== null && item.value !== undefined);
  if (numeric.length === 0) return "";

  const min = Math.min(...numeric.map((item) => item.value));
  const max = Math.max(...numeric.map((item) => item.value));
  const span = max - min || 1;
  const lastIndex = Math.max(samples.length - 1, 1);

  return numeric
    .map(({ index, value }) => {
      const x = (index / lastIndex) * WIDTH;
      const y = PAD_TOP + (1 - (value - min) / span) * (HEIGHT - PAD_TOP - PAD_BOTTOM);
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(" ");
}

export function Chart(kind: ChartKind, samples: TelemetrySample[], durationLabel: string): string {
  const points = chartPolyline(kind, samples);
  const empty = !points;
  const lineClass = kind === "clock" || kind === "throughput" ? "chart__line--clock" : "chart__line";
  return `<div class="chart"><div class="chart__heading"><strong>${chartTitle(kind)}</strong><span>${chartUnit(kind, samples)}</span></div><svg viewBox="0 0 ${WIDTH} ${HEIGHT}" role="img" aria-label="${chartTitle(kind)} chart"><path class="chart__grid" d="M0 30H600 M0 70H600 M0 110H600 M0 150H600" /><path class="chart__axis" d="M0 0V150H600" />${empty ? `<text x="12" y="80" class="chart__empty">No samples yet</text>` : `<polyline points="${points}" fill="none" class="chart__line ${lineClass}" />`}</svg><div class="chart__labels"><span>0</span><span>${durationLabel}</span></div></div>`;
}
