export const routes = [
  "serial",
  "locks",
  "static-specs",
  "speed",
  "speed-results",
  "display",
  "display-fill",
  "controls",
  "keyboard",
  "trackpad",
  "ports",
  "camera-mic",
  "summary",
  "report",
] as const;

export type Route = (typeof routes)[number];

/** Legacy 01→09 hashes redirected into the conveyor. */
const legacyRoutes: Record<string, Route> = {
  promise: "serial",
  inspection: "serial",
  passport: "locks",
  internals: "static-specs",
  "quick-stress": "speed",
  manual: "controls",
  preliminary: "summary",
  "walk-away": "summary",
  "long-stress": "speed",
  final: "report",
};

export const screenTitles: Record<Route, string> = {
  serial: "Serial",
  locks: "Locks",
  "static-specs": "Static specs",
  speed: "Speed check",
  "speed-results": "Speed check",
  display: "Display",
  "display-fill": "Display check",
  controls: "Controls & ports",
  keyboard: "Keyboard",
  trackpad: "Trackpad",
  ports: "Ports",
  "camera-mic": "Camera & Mic",
  summary: "Summary",
  report: "Report",
};

/** Main conveyor steps shown as Step N / 7 (Report is Done). */
export const mainFlow: Route[] = [
  "serial",
  "locks",
  "static-specs",
  "speed",
  "display",
  "controls",
  "summary",
];

const stepIndex: Partial<Record<Route, number>> = {
  serial: 1,
  locks: 2,
  "static-specs": 3,
  speed: 4,
  "speed-results": 4,
  display: 5,
  "display-fill": 5,
  controls: 6,
  keyboard: 6,
  trackpad: 6,
  ports: 6,
  "camera-mic": 6,
  summary: 7,
};

export function wizardStep(route: Route): number | null {
  return stepIndex[route] ?? null;
}

export function parseRoute(hash: string): Route {
  const candidate = hash.replace(/^#\/?/, "").split("?")[0];
  if (routes.includes(candidate as Route)) return candidate as Route;
  if (candidate in legacyRoutes) return legacyRoutes[candidate];
  return "serial";
}

export function routeHash(route: Route): string {
  return `#/${route}`;
}

export function nextRoute(route: Route): Route {
  if (route === "speed-results") return "display";
  if (route === "display-fill") return "controls";
  if (route === "keyboard") return "trackpad";
  if (route === "trackpad") return "ports";
  if (route === "ports") return "camera-mic";
  if (route === "camera-mic") return "controls";
  if (route === "report") return "report";
  const index = mainFlow.indexOf(route);
  if (index < 0) return route;
  if (index === mainFlow.length - 1) return "report";
  return mainFlow[index + 1];
}

export function previousRoute(route: Route): Route {
  if (route === "speed-results") return "speed";
  if (route === "display-fill") return "display";
  if (route === "keyboard" || route === "trackpad" || route === "ports" || route === "camera-mic") {
    return "controls";
  }
  if (route === "report") return "summary";
  if (route === "display") return "speed-results";
  const index = mainFlow.indexOf(route);
  return index <= 0 ? "serial" : mainFlow[index - 1];
}
