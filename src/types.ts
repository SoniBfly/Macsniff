export type ComparisonStatus = "match" | "mismatch" | "unknown";
export type CatalogStatus = "knownConfiguration" | "unlistedConfiguration" | "unknownModel";

export interface SellerPromiseDto {
  model: string | null;
  chip: string | null;
  memoryGb: number | null;
  ssdGb: number | null;
  batteryCyclesMax: number | null;
  price: string | null;
  serial: string | null;
  listingUrl: string | null;
}

export interface HardwareFacts {
  modelIdentifier: string | null;
  modelName: string | null;
  modelNumber: string | null;
  chip: string | null;
  cpuCores: number | null;
  gpuCores: number | null;
  memoryGb: number | null;
  ssdGb: number | null;
  ssdBytes: number | null;
  storageDevice: string | null;
  smartStatus: string | null;
  systemSerial: string | null;
  activationLockStatus: string | null;
}

export interface Comparison {
  field: "model" | "chip" | "cpuCores" | "gpuCores" | "memory" | "ssd";
  promised: string | null;
  actual: string | null;
  status: ComparisonStatus;
}

export interface HardwareReport {
  facts: HardwareFacts;
  comparisons: Comparison[];
  catalogVersion: number;
  catalogStatus: CatalogStatus;
  sources: string[];
  limitations: string[];
}

export type SerialStatus = "match" | "mismatch" | "unknown";

export interface SerialReport {
  system: string | null;
  case: string | null;
  boxSticker: string | null;
  promised: string | null;
  status: SerialStatus;
  coverageUrl: string | null;
}

export interface InspectionSessionDto {
  schemaVersion: number;
  promise: SellerPromiseDto;
  currentScreen: string;
  hardware?: HardwareReport | null;
  caseSerial?: string | null;
  boxSerial?: string | null;
  locks?: LockReport | null;
  findMyConfirmation?: FindMyConfirmation;
  internals?: InternalsReport | null;
  memoryTest?: MemoryTestReport | null;
  speedCheck?: StressReport | null;
  /** Legacy load compat — folded into speedCheck. */
  quickStress?: StressReport | null;
  /** Legacy load compat — folded into speedCheck. */
  longStress?: StressReport | null;
  manual?: ManualTestReport | null;
}

export type ManualStatus = "notTested" | "inProgress" | "pass" | "warn" | "fail";
export type KeyboardLayout = "ansi" | "iso";
export type PortKind = "thunderboltUsbC" | "hdmi" | "sdCard" | "magSafe" | "headphone" | "other";

export interface DisplayReport {
  fillsViewed: string[];
  deadPixels: ManualStatus;
  blotches: ManualStatus;
  backlight: ManualStatus;
  notes: string | null;
}

export interface KeyboardReport {
  layout: KeyboardLayout;
  expectedCodes: string[];
  pressedCodes: string[];
  reservedNotes: string[];
  notes: string | null;
}

export interface TrackpadReport {
  click: ManualStatus;
  rightClick: ManualStatus;
  scroll: ManualStatus;
  pinch: ManualStatus;
  rotate: ManualStatus;
  forceClick: ManualStatus;
  observedEvents: string[];
  notes: string | null;
}

export interface PortCheck {
  id: string;
  label: string;
  kind: PortKind;
  controllerPresent: boolean | null;
  detectionHint: string | null;
  status: ManualStatus;
  notes: string | null;
}

export interface DeviceCheck {
  id: string;
  label: string;
  status: ManualStatus;
  detail: string | null;
  limitations: string[];
}

export interface ManualTestReport {
  display: DisplayReport;
  keyboard: KeyboardReport;
  trackpad: TrackpadReport;
  ports: PortCheck[];
  devices: DeviceCheck[];
  sources: string[];
  limitations: string[];
}


export type LockState = "clean" | "stop" | "unknown";
export type FindMyConfirmation = "unknown" | "signedOut" | "signedIn";

export interface LockCheck {
  state: LockState;
  value: string;
  detail: string;
  source: string;
}

export interface LockReport {
  activationLock: LockCheck;
  findMy: LockCheck;
  mdm: LockCheck;
  dep: LockCheck;
  configurationProfiles: number | null;
  stopFactors: string[];
  sources: string[];
  limitations: string[];
}


export interface BatteryReport {
  cycles: number | null;
  condition: string | null;
  systemHealthPercent: number | null;
  rawHealthPercent: number | null;
  designCapacityMah: number | null;
  fullChargeCapacityMah: number | null;
  currentCapacityMah: number | null;
  serviceRequired: boolean | null;
  promisedCyclesMax: number | null;
  cycleStatus: "withinPromise" | "abovePromise" | "unknown";
  sources: string[];
  limitations: string[];
}

export interface SpeedReport {
  bytesWritten: number;
  readMbps: number;
  writeMbps: number;
  durationMs: number;
  completed: boolean;
  limitations: string[];
}

export interface StorageReport {
  wearPercentage: number | null;
  availableSpare?: number | null;
  smartctlAvailable?: boolean;
  speed: SpeedReport | null;
  sources: string[];
  limitations: string[];
}

export interface MemoryInfo {
  sizeGb: number | null;
  memoryType: string | null;
  manufacturer: string | null;
  sources: string[];
  limitations: string[];
}

export interface MemoryTestReport {
  bytesTested: number;
  patterns: number;
  errors: number;
  durationMs: number;
  completed: boolean;
  limitations: string[];
}

export interface InternalsReport {
  battery: BatteryReport | null;
  storage: StorageReport;
  memory: MemoryInfo | null;
  warnings: string[];
}

export interface JobProgress {
  runId: string;
  phase: string;
  completedBytes: number;
  totalBytes: number;
  sample?: TelemetrySample;
}


export interface TelemetrySample {
  elapsedMs: number;
  cpuScore: number;
  gpuScore: number;
  thermalState: string;
  cpuTemperatureC: number | null;
  gpuTemperatureC: number | null;
  cpuFrequencyGhz: number | null;
  gpuFrequencyGhz: number | null;
  fanRpm?: number | null;
}

export interface StressReport {
  requestedDurationMs: number;
  elapsedMs: number;
  completed: boolean;
  samples: TelemetrySample[];
  cpuDegradationPercent: number | null;
  gpuDegradationPercent: number | null;
  telemetryMode: "basic" | "advanced" | string;
  limitations: string[];
}

export interface WifiNetwork {
  ssid: string;
  signalDbm: number | null;
  noiseDbm: number | null;
  txRateMbps: number | null;
  channel: string | null;
  phyMode: string | null;
  security: string | null;
  connected: boolean;
}

export interface WifiSnapshot {
  adapterPresent: boolean;
  status: string | null;
  current: WifiNetwork | null;
  nearby: WifiNetwork[];
}

export interface BluetoothDevice {
  name: string;
  address: string | null;
  connected: boolean;
  rssiDbm: number | null;
  kind: string | null;
}

export interface BluetoothSnapshot {
  adapterPresent: boolean;
  powered: boolean | null;
  chipset: string | null;
  devices: BluetoothDevice[];
}

export interface RadioSnapshot {
  wifi: WifiSnapshot;
  bluetooth: BluetoothSnapshot;
  sources: string[];
  limitations: string[];
}
