import { expectedCodes, RESERVED_NOTES } from "./keyboard";
import type {
  DeviceCheck,
  DisplayReport,
  KeyboardLayout,
  KeyboardReport,
  ManualStatus,
  ManualTestReport,
  PortCheck,
  TrackpadReport,
} from "./types";

export const FILL_COLORS = [
  { name: "Red", color: "#ed332c" },
  { name: "Green", color: "#24a148" },
  { name: "Blue", color: "#2864dc" },
  { name: "White", color: "#fffdf5" },
  { name: "Black", color: "#15130f" },
] as const;

export function defaultDevices(): DeviceCheck[] {
  return [
    {
      id: "camera",
      label: "Camera",
      status: "notTested",
      detail: null,
      limitations: ["Requires camera permission. Denial is not tested, not a fail."],
    },
    {
      id: "microphone",
      label: "Microphone",
      status: "notTested",
      detail: null,
      limitations: ["Requires microphone permission. Denial is not tested, not a fail."],
    },
    {
      id: "speakers",
      label: "Left / right speakers",
      status: "notTested",
      detail: null,
      limitations: ["Confirm left and right channels by ear."],
    },
    {
      id: "wifi",
      label: "Wi-Fi",
      status: "notTested",
      detail: null,
      limitations: ["Adapter presence is not proof of a working radio."],
    },
    {
      id: "bluetooth",
      label: "Bluetooth",
      status: "notTested",
      detail: null,
      limitations: ["Pair or connect a known-good device to confirm the radio."],
    },
  ];
}

export function defaultPorts(): PortCheck[] {
  return [
    port("tb-usb-1", "USB-C / TB 1", "thunderboltUsbC"),
    port("tb-usb-2", "USB-C / TB 2", "thunderboltUsbC"),
    port("tb-usb-3", "USB-C / TB 3", "thunderboltUsbC"),
    port("hdmi", "HDMI", "hdmi"),
    port("sd-card", "SD card", "sdCard"),
    port("magsafe", "MagSafe", "magSafe"),
  ];
}

function port(id: string, label: string, kind: PortCheck["kind"]): PortCheck {
  return {
    id,
    label,
    kind,
    controllerPresent: null,
    detectionHint: null,
    status: "notTested",
    notes: null,
  };
}

export function defaultDisplay(): DisplayReport {
  return {
    fillsViewed: [],
    deadPixels: "notTested",
    blotches: "notTested",
    backlight: "notTested",
    notes: null,
  };
}

export function defaultKeyboard(layout: KeyboardLayout = "ansi"): KeyboardReport {
  return {
    layout,
    expectedCodes: expectedCodes(layout),
    pressedCodes: [],
    reservedNotes: [...RESERVED_NOTES],
    notes: null,
  };
}

export function defaultTrackpad(): TrackpadReport {
  return {
    click: "notTested",
    rightClick: "notTested",
    scroll: "notTested",
    pinch: "notTested",
    rotate: "notTested",
    forceClick: "notTested",
    observedEvents: [],
    notes: null,
  };
}

export function defaultManualReport(): ManualTestReport {
  return {
    display: defaultDisplay(),
    keyboard: defaultKeyboard(),
    trackpad: defaultTrackpad(),
    ports: defaultPorts(),
    devices: defaultDevices(),
    sources: [],
    limitations: [
      "Display defects are user observations; Macsniff never auto-passes a panel.",
      "Controllers do not prove a physical port works — plug in a known-good device.",
      "Camera/microphone permission denial is recorded as not tested, not a fail.",
      "Touch ID, power, Globe/Fn and some media keys may not reach the WebView.",
    ],
  };
}

export function ensureManual(report: ManualTestReport | null | undefined): ManualTestReport {
  return report ?? defaultManualReport();
}

export function cycleManualStatus(current: ManualStatus): ManualStatus {
  const order: ManualStatus[] = ["notTested", "pass", "warn", "fail"];
  const index = order.indexOf(current);
  return order[(index + 1) % order.length] ?? "notTested";
}

export function aggregateStatus(statuses: ManualStatus[]): ManualStatus {
  if (statuses.length === 0 || statuses.every((status) => status === "notTested")) return "notTested";
  if (statuses.includes("fail")) return "fail";
  if (statuses.includes("warn")) return "warn";
  if (statuses.some((status) => status === "notTested" || status === "inProgress")) return "inProgress";
  return "pass";
}

export function displayOverall(display: DisplayReport): ManualStatus {
  return aggregateStatus([display.deadPixels, display.blotches, display.backlight]);
}

export function keyboardOverall(keyboard: KeyboardReport): ManualStatus {
  if (keyboard.pressedCodes.length === 0) return "notTested";
  if (keyboard.pressedCodes.length >= keyboard.expectedCodes.length) return "pass";
  if (keyboard.pressedCodes.length * 2 >= keyboard.expectedCodes.length) return "warn";
  return "inProgress";
}

export function trackpadOverall(trackpad: TrackpadReport): ManualStatus {
  return aggregateStatus([
    trackpad.click,
    trackpad.rightClick,
    trackpad.scroll,
    trackpad.forceClick,
  ]);
}

export function portsOverall(report: ManualTestReport): ManualStatus {
  return aggregateStatus([
    ...report.ports.map((port) => port.status),
    ...report.devices.map((device) => device.status),
  ]);
}

export function statusLabel(status: ManualStatus): string {
  switch (status) {
    case "pass":
      return "pass";
    case "warn":
      return "warn";
    case "fail":
      return "fail";
    case "inProgress":
      return "in progress";
    default:
      return "not tested";
  }
}

export function statusToTone(status: ManualStatus): "done" | "active" | "todo" | "warn" | "fail" {
  switch (status) {
    case "pass":
      return "done";
    case "warn":
      return "warn";
    case "fail":
      return "fail";
    case "inProgress":
      return "active";
    default:
      return "todo";
  }
}

export function pipTone(status: ManualStatus): "green" | "yellow" | "off" {
  if (status === "pass") return "green";
  if (status === "warn" || status === "inProgress") return "yellow";
  if (status === "fail") return "yellow";
  return "off";
}

export function mergeDiscoveredPorts(
  current: ManualTestReport,
  discovered: ManualTestReport,
): ManualTestReport {
  const previous = new Map(current.ports.map((port) => [port.id, port]));
  const ports = discovered.ports.map((port) => {
    const existing = previous.get(port.id);
    return existing
      ? {
          ...port,
          status: existing.status,
          notes: existing.notes,
        }
      : port;
  });
  return {
    ...current,
    ports,
    sources: discovered.sources.length > 0 ? discovered.sources : current.sources,
    limitations: Array.from(new Set([...current.limitations, ...discovered.limitations])),
  };
}
