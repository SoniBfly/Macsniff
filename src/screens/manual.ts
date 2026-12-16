import { Button, Checkbox, escapeHtml, Stamp, Tip } from "../components";
import {
  displayOverall,
  ensureManual,
  FILL_COLORS,
  keyboardOverall,
  portsOverall,
  statusLabel,
  statusToTone,
  trackpadOverall,
} from "../manual-state";
import { state } from "../store";
import type { BluetoothDevice, ManualStatus, RadioSnapshot, TrackpadReport, WifiNetwork } from "../types";

function observationRow(id: string, label: string, status: ManualStatus): string {
  return `<button class="observation-row" type="button" data-action="cycle-display" data-field="${id}">${Checkbox(statusToTone(status))}<span>${escapeHtml(label)}</span><strong>${statusLabel(status)}</strong></button>`;
}

export function DisplayScreen(): string {
  const manual = ensureManual(state.manual);
  const display = manual.display;
  const overall = displayOverall(display);
  const viewed = display.fillsViewed.length;
  const stamp = overall === "pass"
    ? Stamp("PANEL OK", "success")
    : overall === "fail"
      ? Stamp("PANEL BAD", "danger")
      : overall === "warn"
        ? Stamp("CHECK PANEL", "warn")
        : Stamp("NOT MARKED", "warn");
  const chips = FILL_COLORS.map((fill, index) => {
    const seen = display.fillsViewed.includes(fill.name);
    return `<button class="color-chip${seen ? " color-chip--seen" : ""}" data-action="start-fill" data-fill="${index}"><i style="background:${fill.color}"></i>${fill.name}</button>`;
  }).join("");
  return `<div class="manual-grid"><div><h2>Display</h2><div class="color-row">${chips}</div><p class="muted small">${viewed} / ${FILL_COLORS.length} fills viewed</p><div class="observation-list">${observationRow("deadPixels", "Dead pixels", display.deadPixels)}${observationRow("blotches", "Blotches / clouding", display.blotches)}${observationRow("backlight", "Even backlight / bleed", display.backlight)}</div><div class="manual-result">${stamp}</div></div><div class="display-tip">${Tip("Stand a little to the side during the white and black fills to catch bleed and clouding.")}${Button({ label: "Start full-screen fill", action: "start-fill" })}</div></div>`;
}

function trackpadItem(field: keyof Pick<TrackpadReport, "click" | "rightClick" | "scroll" | "pinch" | "rotate" | "forceClick">, label: string, optional = false): string {
  const trackpad = ensureManual(state.manual).trackpad;
  const status = trackpad[field];
  return `<button class="trackpad-item" type="button" data-action="cycle-trackpad" data-field="${field}">${Checkbox(statusToTone(status))}<span>${escapeHtml(label)}${optional ? " <em>optional</em>" : ""}</span></button>`;
}

export function KeyboardScreen(): string {
  const manual = ensureManual(state.manual);
  const keyboard = manual.keyboard;
  const trackpad = manual.trackpad;
  const keyOverall = keyboardOverall(keyboard);
  const padOverall = trackpadOverall(trackpad);
  const stamp = keyOverall === "pass" && padOverall === "pass"
    ? Stamp("INPUT OK", "success")
    : Stamp("INPUT", "warn");
  return `<div class="manual-grid"><div><h2>Keyboard & trackpad</h2><p class="muted small">${keyboard.pressedCodes.length} / ${keyboard.expectedCodes.length} keys · trackpad ${statusLabel(padOverall)}</p><div class="trackpad-list">${trackpadItem("click", "Click")}${trackpadItem("rightClick", "Right click")}${trackpadItem("scroll", "Scroll")}${trackpadItem("forceClick", "Force click")}</div><div class="manual-result">${stamp}</div></div><div>${Tip("Legacy keyboard tab — wizard conveyor is the primary path.")}</div></div>`;
}

export function PortsScreen(): string {
  const manual = ensureManual(state.manual);
  const overall = portsOverall(manual);
  return `<div class="manual-grid"><div><h2>Ports & devices</h2><p class="muted small">Overall: ${statusLabel(overall)}</p></div></div>`;
}

export function DisplayFillScreen(): string {
  const fill = FILL_COLORS[state.fillIndex] ?? FILL_COLORS[0];
  return `<main class="display-fill" style="background:${fill.color}" data-action="fill-next"><div class="fill-hint">${state.fillIndex + 1} / ${FILL_COLORS.length} &nbsp; ${fill.name} &nbsp; · &nbsp; click for next &nbsp; · &nbsp; Esc to finish</div></main>`;
}

function signalBars(dbm: number | null | undefined): string {
  if (dbm == null || Number.isNaN(dbm)) {
    return `<span class="signal-bars signal-bars--unknown" title="No RSSI"><i></i><i></i><i></i><i></i></span>`;
  }
  // Typical Wi-Fi / BT: >= -50 strong … < -80 weak
  const level = dbm >= -50 ? 4 : dbm >= -60 ? 3 : dbm >= -70 ? 2 : dbm >= -80 ? 1 : 0;
  const cells = [0, 1, 2, 3]
    .map((index) => `<i class="${index < level ? "is-on" : ""}"></i>`)
    .join("");
  return `<span class="signal-bars" title="${dbm} dBm">${cells}</span>`;
}

function wifiRow(network: WifiNetwork): string {
  const meta = [
    network.signalDbm != null ? `${network.signalDbm} dBm` : null,
    network.txRateMbps != null ? `${network.txRateMbps} Mbps link` : null,
    network.channel,
    network.security,
  ]
    .filter(Boolean)
    .join(" · ");
  return `<li class="radio-list__item${network.connected ? " is-connected" : ""}"><div class="radio-list__main">${signalBars(network.signalDbm)}<strong>${escapeHtml(network.ssid)}</strong>${network.connected ? "<em>connected</em>" : ""}</div><span>${escapeHtml(meta || "—")}</span></li>`;
}

function btRow(device: BluetoothDevice): string {
  const meta = [
    device.connected ? "connected" : "not connected",
    device.rssiDbm != null ? `${device.rssiDbm} dBm` : null,
    device.kind,
  ]
    .filter(Boolean)
    .join(" · ");
  return `<li class="radio-list__item${device.connected ? " is-connected" : ""}"><div class="radio-list__main">${signalBars(device.rssiDbm)}<strong>${escapeHtml(device.name)}</strong></div><span>${escapeHtml(meta)}</span></li>`;
}

function radioBody(kind: "wifi" | "bluetooth", snapshot: RadioSnapshot | null, loading: boolean, error: string | null): string {
  if (loading) return `<p class="muted small">Reading radios via system_profiler…</p>`;
  if (error) return `<p class="wizard-note">${escapeHtml(error)}</p>`;
  if (!snapshot) return `<p class="muted small">No snapshot yet.</p>`;

  if (kind === "wifi") {
    const wifi = snapshot.wifi;
    if (!wifi.adapterPresent) {
      return `<p class="wizard-note">No Wi-Fi interface reported.</p>`;
    }
    const current = wifi.current
      ? `<div class="radio-section"><div class="radio-current__title">Current link</div><ul class="radio-list">${wifiRow(wifi.current)}</ul></div>`
      : `<p class="muted small">Not associated with a Wi-Fi network.</p>`;
    const nearby = wifi.nearby.length
      ? `<div class="radio-section"><div class="radio-current__title">Nearby networks</div><ul class="radio-list">${wifi.nearby.map(wifiRow).join("")}</ul></div>`
      : `<p class="muted small">No nearby networks listed.</p>`;
    return `${current}${nearby}<p class="muted small">Link Mbps is PHY rate, not a download speed test. Nearby SSIDs often have no RSSI from system_profiler.</p>`;
  }

  const bt = snapshot.bluetooth;
  if (!bt.adapterPresent) {
    return `<p class="wizard-note">No Bluetooth controller reported.</p>`;
  }
  const power = bt.powered == null ? "unknown" : bt.powered ? "on" : "off";
  const head = `<p class="muted small">Controller ${escapeHtml(power)}${bt.chipset ? ` · ${escapeHtml(bt.chipset)}` : ""}</p>`;
  const list = bt.devices.length
    ? `<ul class="radio-list">${bt.devices.map(btRow).join("")}</ul>`
    : `<p class="muted small">No paired / recently seen devices.</p>`;
  return `${head}<div class="radio-section"><div class="radio-current__title">Devices</div>${list}</div><p class="muted small">RSSI appears when macOS reports it. This is not a full LE advertisement scan.</p>`;
}

export function DeviceModalMarkup(): string {
  if (!state.deviceModal) return "";
  if (state.deviceModal === "camera") {
    return `<div class="modal-backdrop" data-action="close-device-modal"><section class="modal modal--device" role="dialog" aria-modal="true"><button class="modal__close" data-action="close-device-modal" aria-label="Close">×</button><span class="eyebrow">CAMERA</span><h2>Does the image look right?</h2><video class="device-preview" id="device-camera" autoplay playsinline muted></video><p class="muted small">Permission denial is recorded as not tested.</p><div class="modal-actions">${resultButtons("camera")}</div></section></div>`;
  }
  if (state.deviceModal === "microphone") {
    return `<div class="modal-backdrop" data-action="close-device-modal"><section class="modal modal--device" role="dialog" aria-modal="true"><button class="modal__close" data-action="close-device-modal" aria-label="Close">×</button><span class="eyebrow">MICROPHONE</span><h2>Speak and watch the level.</h2><div class="mic-meter"><div class="mic-meter__bar" id="mic-level"></div></div><p class="muted small">Audio is not recorded. Permission denial is not tested.</p><div class="modal-actions">${resultButtons("microphone")}</div></section></div>`;
  }
  if (state.deviceModal === "speakers") {
    return `<div class="modal-backdrop" data-action="close-device-modal"><section class="modal modal--device" role="dialog" aria-modal="true"><button class="modal__close" data-action="close-device-modal" aria-label="Close">×</button><span class="eyebrow">SPEAKERS</span><h2>Left, then right.</h2><div class="speaker-actions"><button class="button button--secondary" data-action="play-speaker" data-channel="left">Play left</button><button class="button button--secondary" data-action="play-speaker" data-channel="right">Play right</button></div><p class="muted small">Confirm each channel by ear.</p><div class="modal-actions">${resultButtons("speakers")}</div></section></div>`;
  }
  if (state.deviceModal === "wifi") {
    return `<div class="modal-backdrop" data-action="close-device-modal"><section class="modal modal--device modal--radio" role="dialog" aria-modal="true"><button class="modal__close" data-action="close-device-modal" aria-label="Close">×</button><span class="eyebrow">WI-FI</span><h2>Radio snapshot</h2>${radioBody("wifi", state.radioSnapshot, state.radioLoading, state.radioError)}<div class="modal-actions">${Button({ label: "Refresh", tone: "ghost", action: "refresh-radio" })}${resultButtons("wifi")}</div></section></div>`;
  }
  return `<div class="modal-backdrop" data-action="close-device-modal"><section class="modal modal--device modal--radio" role="dialog" aria-modal="true"><button class="modal__close" data-action="close-device-modal" aria-label="Close">×</button><span class="eyebrow">BLUETOOTH</span><h2>Radio snapshot</h2>${radioBody("bluetooth", state.radioSnapshot, state.radioLoading, state.radioError)}<div class="modal-actions">${Button({ label: "Refresh", tone: "ghost", action: "refresh-radio" })}${resultButtons("bluetooth")}</div></section></div>`;
}

function resultButtons(deviceId: string): string {
  return `<button class="button button--primary" data-action="device-result" data-device-id="${deviceId}" data-result="pass">Pass</button><button class="button button--secondary" data-action="device-result" data-device-id="${deviceId}" data-result="warn">Warn</button><button class="button button--danger" data-action="device-result" data-device-id="${deviceId}" data-result="fail">Fail</button><button class="button button--ghost" data-action="device-result" data-device-id="${deviceId}" data-result="notTested">Not tested</button>`;
}
