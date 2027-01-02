/** Typed access to the Rust core. No logic here: commands in, events out. */
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type Activity = "bike" | "longboard" | "mtb" | "hike" | "ski_tour" | "other" | "flight";
export const ACTIVITIES: Activity[] = ["bike", "longboard", "mtb", "hike", "ski_tour", "other"];

export interface Fix {
  lat: number;
  lon: number;
  ele: number | null;
  time_ms: number;
  h_accuracy_m: number | null;
  speed_mps: number | null;
  course_deg: number | null;
}

export interface TrackStats {
  distance_m: number;
  ascent_m: number;
  descent_m: number;
  max_speed_mps: number;
  avg_moving_speed_mps: number;
  avg_total_speed_mps: number;
  total_time_s: number;
  moving_time_s: number;
  min_ele_m: number | null;
  max_ele_m: number | null;
  points_total: number;
  points_used: number;
}

export type Line = [number, number][][];

export interface RecordingStatus {
  phase: "idle" | "recording" | "paused";
  track_id: string | null;
  activity: Activity | null;
  stats: TrackStats | null;
  appended: { segment: number; lon: number; lat: number }[];
}

export interface TrackRecord {
  id: string;
  name: string | null;
  activity: Activity;
  state: "recording" | "paused" | "finished";
  started_at_ms: number | null;
  ended_at_ms: number | null;
  stats: TrackStats | null;
  created_at_ms: number;
  updated_at_ms: number;
  /** Who sent it, if it was taken over from a message; empty for someone who is not among the contacts. */
  taken_from: string | null;
  /** Whether it counts in statistics and records. */
  counts: boolean;
  /** Extra load carried on the tour in grams; `null` for none. */
  extra_load_g: number | null;
}

export interface RecordingState {
  status: RecordingStatus;
  line: Line;
  interrupted: TrackRecord | null;
}

export type SegmentReason = "start" | "activity_change" | "resume" | "gap" | "rest" | "rest_end" | "continue";

/** A section (segment) of a stored track. */
export interface SectionDetail {
  /** Position among the segments, as in `TrackDetail.line`. */
  index: number;
  activity: Activity;
  reason: SegmentReason;
  /** Time of its first fix; 0 without fixes. */
  start_ms: number;
  end_ms: number;
  stats: TrackStats;
}

export type MediaKind = "photo" | "voice" | "text";
export type MediaSource = "camera" | "library" | "typed" | "spoken";

export interface MediaRecord {
  id: string;
  track_id: string;
  /** `null` for the whole track. */
  segment_id: string | null;
  kind: MediaKind;
  source: MediaSource;
  time_ms: number | null;
  lat: number | null;
  lon: number | null;
  /** Path of its file relative to the data folder; `null` for a note without audio. */
  file: string | null;
  text: string | null;
  /** Whether `text` was transcribed from the recorded voice. */
  transcribed: boolean;
  created_at_ms: number;
  updated_at_ms: number;
  rev: number;
  /** File name before the import, if known. */
  original_name: string | null;
}

/** Language of voice notes; `auto`: whisper recognises it. */
export type SpeechLanguage = "de" | "auto";

export interface WhisperStatus {
  program: string | null;
  model: boolean;
  model_size_bytes: number;
  /** Fraction 0 to 1 of a running model download. */
  downloading: number | null;
  language: SpeechLanguage;
}

/** Where the file of a photo or note is, as far as this computer knows. */
export type FileState = "here" | "fetching" | "on_demand" | "not_uploaded" | "missing";

export interface MediaDetail {
  record: MediaRecord;
  /** Index of its section; `null` for the whole track. */
  section: number | null;
  /** `here` also when no file belongs to it. */
  file_state: FileState;
}

/** What became of pictures to be added; `failed` holds the paths of those that were not. */
export interface AddedPhotos {
  added: MediaDetail[];
  failed: string[];
}

/** What the pace of a recording looks like, where that does not fit its sport. */
export type Hint = "longboard" | "bike" | "car" | "partly_car";

/** A tour whose pace does not fit its sport. */
export interface Suspect {
  id: string;
  hint: Hint;
  /** The one it is stored with. */
  activity: Activity;
  distance_m: number;
  median_kmh: number;
  /** Way of the stretches that only a car explains. */
  car_m: number;
}

export interface TourCheck {
  /** Newest first. */
  suspects: Suspect[];
  /** The day of the first longboard tour, `YYYY-MM-DD`; without it none is looked for. */
  longboard_since: string | null;
  /** Tours that were judged, and those marked as fine. */
  checked: number;
  /** Tours whose points are not on this computer or that cannot be read. */
  waiting: number;
}

/** What became of the tours that were to have another sport. */
export interface SportsChanged {
  /** Those that have it now, also if they had it before. */
  changed: string[];
  failed: number;
}

export type ImportMode = "default" | "replace_track" | "recreate";

/** What came of a GPX file. */
export interface GpxImport {
  imported: TrackRecord[];
  /** Tours that were there already; nothing was changed. */
  known: string[];
  /** Its tours that were deleted in Base; only `recreate` makes them again. */
  deleted: string[];
}

export type TourImport =
  | { kind: "imported"; track: TrackRecord; added: number }
  | { kind: "merged"; track: TrackRecord; added: number; track_changed: boolean }
  | { kind: "deleted"; track_id: string; name: string | null };

/** A flight in the list. */
export interface FlightEntry {
  id: string;
  /** Whether it counts. */
  confirmed: boolean;
  has_track: boolean;
  start_ms: number | null;
  /** `YYYY-MM-DD` as entered by hand; `null` with a track. */
  date: string | null;
  duration_s: number | null;
  takeoff_site: string | null;
}

/** Asks whether a recording is of a flight that is there already. */
export interface FlightQuestion {
  recording: string;
  label: string;
  start_ms: number;
  end_ms: number;
  flight: string;
}

/** Flights before the log began; they count in the total. */
export interface StartValue {
  flights: number;
  /** Their time in the air, if known. */
  minutes: number | null;
}

/** Everything the list of tours and flights shows, read at the same moment. */
export interface ToursOverview {
  tracks: TrackRecord[];
  /** The activities of the sections of each track, rests left out. */
  activities: Record<string, Activity[]>;
  flights: FlightEntry[];
  questions: FlightQuestion[];
  start_value: StartValue;
}

// --- messages between users (mirrors core-app::messages) ---

export interface Contact {
  id: string;
  name: string;
  /** Whether the person may be written to (listed at the server). */
  listed: boolean;
}

export interface ChatSummary {
  peer: string;
  /** Empty for someone who is not among the contacts. */
  name: string;
  /** Empty if the last message has an attachment and no text. */
  last_text: string;
  /** What the last message carries; `null` for text alone. */
  last_attachment: PreviewKind | null;
  last_at_ms: number;
  last_from_me: boolean;
  unread: number;
}

export type MessageState = { kind: "sent" } | { kind: "pending" } | { kind: "failed"; reason: string };

/** `unknown`: of a newer version. */
export type AttachmentKind = "image" | "point" | "route" | "tour" | "live" | "call" | "unknown";

/** What the list calls it: `live_end` is the message that a live position is over, `call_missed` a call not taken. */
export type PreviewKind = AttachmentKind | "live_end" | "call_missed";

/** How a voice call ended. */
export type CallOutcome = "answered" | "no_answer" | "declined" | "busy" | "cancelled" | "failed";

/**
 * Where the file of an attachment is: `waiting`: not at the server yet; `loading`: comes by itself;
 * `not_fetched`: comes when asked for (`messages.fetch`); `failed`: not fetched, or of an own message not sent.
 */
export type AttachmentFile = "here" | "waiting" | "loading" | "not_fetched" | "failed";

/** What a message carries. `taken`: the own tour or route made from it, if it is there. */
export type AttachmentView =
  | { kind: "image"; width: number; height: number; file: AttachmentFile }
  | ({ kind: "point" } & PlacePoint)
  | {
      kind: "route";
      name: string;
      profile: string;
      distance_m: number;
      ascent_m: number | null;
      file: AttachmentFile;
      taken: string | null;
    }
  | {
      kind: "tour";
      name: string | null;
      activity: Activity;
      started_at_ms: number | null;
      stats: TrackStats | null;
      /** Photos and notes known here so far. */
      photos: number;
      notes: number;
      /** How many photos and notes were sent, and how many of them are here with their file. */
      parts: number;
      parts_here: number;
      file: AttachmentFile;
      taken: string | null;
      /** What taking over again still lacks (0 without an own tour), and how many of that could be added now. */
      missing: number;
      can_add: number;
    }
  /** A live position begins (then `until_ms` is its end, `null`: until stopped, and `running` whether it goes on), or is over. */
  | { kind: "live"; begins: boolean; until_ms: number | null; running: boolean }
  /** A voice call that is over. */
  | { kind: "call"; outcome: CallOutcome; duration_s: number | null }
  | { kind: "unknown" };

/** A place to send. */
export interface PlacePoint {
  lat: number;
  lon: number;
  name: string;
  address: string | null;
}

/** A tour on its way; `left_out`: photos and notes that could not go along. */
export interface SentTourMessage {
  id: string;
  left_out: number;
}

/** A photo or note of a tour in a message; its file: `messageMediaUrl(id)`. */
export interface PreviewMedia {
  id: string;
  kind: MediaKind;
  lat: number | null;
  lon: number | null;
  time_ms: number | null;
  text: string | null;
  /** `here` also for a note without a file. */
  file: AttachmentFile;
}

/** A tour in a message, to be looked at before it is taken over. */
export interface TourPreview {
  name: string | null;
  activity: Activity;
  line: Line;
  stats: TrackStats;
  media: PreviewMedia[];
}

/** What a message was taken over as. */
export interface TakenOver {
  /** The own tour or route. */
  item: string;
  kind: "tour" | "route";
  /** Photos and notes that came with this call. */
  added: number;
  /** Those that are not here yet; taking over again later adds them. */
  missing: number;
  /** It was there before. */
  existed: boolean;
}

export interface MessageView {
  id: string;
  from_me: boolean;
  /** Empty only with an attachment. */
  text: string;
  attachment: AttachmentView | null;
  sent_at_ms: number;
  state: MessageState;
  /** Of an own message: files the server does not have yet. */
  files_waiting: number;
}

// --- gear and modules (mirrors core-pack and core-app::pack) ---

export type GearCategory =
  | "clothing"
  | "shoes"
  | "safety"
  | "sport_gear"
  | "tools"
  | "tech"
  | "overnight"
  | "food"
  | "other";
export { GEAR_CATEGORIES, PACK_SPORTS } from "./gear-logic";
export type PackSport = "road_bike" | "trekking" | "mtb" | "longboard" | "hike" | "ski_tour";
export type DurationCondition = "any" | "multi_day" | "tent";
export interface GearInput {
  name: string;
  category: GearCategory;
  weight_g: number | null;
  worn: boolean;
}
/** `modules`: in how many modules the gear is used. */
export interface GearView extends GearInput {
  id: string;
  modules: number;
}
export interface ModuleItem {
  gear: string;
  count: number;
}
export interface Conditions {
  sports: PackSport[];
  duration: DurationCondition;
  min_ele_m: number | null;
  manual_only: boolean;
}
export interface ModuleInput {
  name: string;
  conditions: Conditions;
  items: ModuleItem[];
}
export interface WeightSum {
  total_g: number;
  pack_g: number;
  /** Names of the gear without a weight. */
  missing: string[];
  /** How many gear entries the module has; one with a count of 2 is one. */
  gear_count: number;
}
export interface ModuleView extends ModuleInput {
  id: string;
  weight: WeightSum;
}
export interface PackOverview {
  gear: GearView[];
  modules: ModuleView[];
}

// --- packing list of a route (mirrors core-pack::list and core-app::pack_list) ---

export type TourLength = "day" | "multi_day" | "multi_day_tent";
export interface SportState {
  sport: PackSport;
  on: boolean;
  from_route: boolean;
}
export interface ModuleState {
  id: string;
  name: string;
  on: boolean;
  automatic: boolean;
  manual_only: boolean;
}
export interface ListItem {
  id: string;
  name: string;
  weight_g: number | null;
  worn: boolean;
  count: number;
  checked: boolean;
  sources: string[];
  by_hand: boolean;
}
export interface ListGroup {
  category: GearCategory;
  items: ListItem[];
}
export interface RemovedItem {
  id: string;
  name: string;
}
export interface PackList {
  length: TourLength;
  sports: SportState[];
  modules: ModuleState[];
  groups: ListGroup[];
  removed: RemovedItem[];
  weight: WeightSum;
  packed: number;
  total: number;
}
export interface PackListView {
  route_id: string;
  route_name: string;
  exists: boolean;
  has_modules: boolean;
  list: PackList;
}

// --- statistics (mirrors `core-stats` and `core-app::statistics`) -----------

/** A span of time: from inclusive, to exclusive; the days are local `YYYY-MM-DD`. */
export interface Span {
  from_ms: number;
  to_ms: number;
  from_day: string;
  to_day: string;
}

/** The measure the sports are ordered by; "time" is time in motion. */
export type StatsMetric = "time" | "distance" | "ascent" | "energy";

export interface StatsQuery {
  /** `null` = "Gesamt", everything. */
  period: Span | null;
  /** The period before, summed separately; `null` for "Gesamt". */
  previous: Span | null;
  /** One bar per span, in this order. */
  bars: Span[];
  metric: StatsMetric;
}

/** A ladder of thresholds; values in metres, flights or hours. */
export type Ladder = "ascent" | "distance" | { distance_of: Activity } | "flights" | "flight_hours";

export interface Milestone {
  ladder: Ladder;
  /** The total so far. */
  current: number;
  /** The highest step reached, if any. */
  reached: number | null;
  /** When `reached` was passed; `null` if undated entries alone reached it. */
  reached_at_ms: number | null;
  /** The next step; `null` above the last one. */
  next: number | null;
  /** What is left to the next step, never negative; `null` above the last one. */
  remaining: number | null;
}

export interface TourSums {
  distance_m: number;
  ascent_m: number;
  descent_m: number;
  moving_s: number;
  /** Pause of the moving sections plus the whole time of the rests. */
  pause_s: number;
  tours: number;
  /** Net kcal of the counted tours, rounded by the core; `null` without body data or without any value. */
  energy_kcal: number | null;
  /** Counted tours without a value for the whole tour (no body data, no times, a sport without a model). */
  energy_missing: number;
}

export interface SportRow {
  activity: Activity;
  distance_m: number;
  ascent_m: number;
  descent_m: number;
  moving_s: number;
  /** Net kcal of this sport, rounded by the core; `null` without a value. */
  energy_kcal: number | null;
}

export interface TourBar {
  moving_s: number;
  distance_m: number;
  ascent_m: number;
  /** Net kcal, rounded by the core; 0 without a value. */
  energy_kcal: number;
}

export type TourRecordKind = "longest_tour" | "most_ascent" | "longest_moving" | "highest_point" | "top_speed";

export interface TourRecord {
  kind: TourRecordKind;
  /** `null` for a record over the whole tour. */
  activity: Activity | null;
  /** Metres, seconds or metres per second, after `kind`. */
  value: number;
  tour: string;
  name: string | null;
}

export interface TourStatistics {
  sums: TourSums;
  previous: TourSums | null;
  sports: SportRow[];
  bars: TourBar[];
  records: TourRecord[];
  milestones: Milestone[];
  /** Finished tours that have no usable section values yet. */
  waiting: number;
  /** Complete, readable body data are there: without them no tour has an energy. */
  body: boolean;
}

export interface FlightSums {
  flights: number;
  seconds: number;
  /** The time is a minimum: a counted flight (or the start value) has no duration. */
  at_least: boolean;
  longest_s: number | null;
  /** Distinct non-empty site names. */
  sites: number;
}

export interface FlightBar {
  seconds: number;
  flights: number;
}

export type FlightRecordKind = "longest" | "path" | "altitude" | "climb" | "sink";

export interface FlightRecord {
  kind: FlightRecordKind;
  /** Seconds, metres or metres per second (sink negative), after `kind`. */
  value: number;
  flight: string;
  label: string;
}

export interface FlightStatistics {
  sums: FlightSums;
  previous: FlightSums | null;
  /** The start value; only without a period, and only if it has flights. */
  before: { flights: number; minutes: number | null } | null;
  bars: FlightBar[];
  records: FlightRecord[];
  milestones: Milestone[];
}

/** Where the statistics of the account begin, for the choice of periods. */
export interface StatisticsExtent {
  first_tour_ms: number | null;
  first_flight_ms: number | null;
  /** Earliest `YYYY-MM-DD` of a flight entered by hand without a time. */
  first_flight_day: string | null;
  /** The account has a counted flight or a start value. */
  has_flights: boolean;
}

/** When a flight happened, as entered by hand. */
export interface HandTime {
  /** `YYYY-MM-DD` */
  date: string;
  start_ms: number | null;
  duration_s: number | null;
}

export type Launch = { kind: "hill" | "winch" } | { kind: "other"; text: string };

export interface FlightFields {
  pilot: string | null;
  glider: string | null;
  launch: Launch | null;
  takeoff_site: string | null;
  landing_site: string | null;
}

/** A new value of one field of a flight. A blank text removes the value. */
export type FlightChange =
  | { field: "pilot" | "glider" | "takeoff_site" | "landing_site"; value: string }
  | { field: "launch"; value: Launch | null }
  | { field: "hand"; value: HandTime };

export type FlightMode = "default" | "recreate";

export type FlightImport =
  | { kind: "imported"; flight: string }
  /** Stored, but it may be of a flight that is there already. */
  | { kind: "waiting"; recording: string }
  /** `flight` is `null` while the recording has none. */
  | { kind: "known"; flight: string | null }
  /** Its flight, which began at `start_ms`, was deleted; nothing was stored. */
  | { kind: "deleted"; recording: string; start_ms: number };

export interface RecordingInfo {
  id: string;
  /** The device, else the name of the file. */
  label: string;
  /** Whether the flight has its track from it. */
  active: boolean;
  /** Takeoff and landing. */
  start_ms: number;
  end_ms: number;
  /** First and last point of the file. */
  first_ms: number;
  last_ms: number;
  /** Whether the pilot set takeoff and landing. */
  corrected: boolean;
  note: "detected" | "no_takeoff" | "several_takeoffs" | "marked_no_takeoff";
  /** Damaged lines of the file. */
  damaged: number;
}

export type AltitudeSource = "gps" | "pressure";

export interface FlightData {
  start_ms: number;
  end_ms: number;
  duration_s: number;
  altitude_source: AltitudeSource | null;
  start_altitude_m: number | null;
  end_altitude_m: number | null;
  max_altitude_m: number | null;
  distance_m: number;
  straight_distance_m: number;
  avg_speed_mps: number;
  climb_source: AltitudeSource | null;
  /** Negative if the flight only sinks. */
  max_climb_mps: number | null;
  /** The strongest sink. */
  min_climb_mps: number | null;
}

export interface FlightProfilePoint {
  time_ms: number;
  lat: number;
  lon: number;
  ele: number | null;
}

export interface FlightDetail {
  entry: FlightEntry;
  by_hand: boolean;
  /** As entered; with a track it counts only once that is gone. */
  hand: HandTime | null;
  fields: FlightFields;
  recordings: RecordingInfo[];
  data: FlightData | null;
  profile: FlightProfilePoint[];
  /** The server's state of the flight still waits for recordings to arrive. */
  pending: boolean;
}

export interface TrackDetail {
  record: TrackRecord;
  line: Line;
  /** Statistics with elevation from the terrain model, if it covers the track. */
  dem_stats: TrackStats | null;
  sections: SectionDetail[];
  /** Photos and notes, by time. */
  media: MediaDetail[];
  /** `null` for a tour, and for a flight without any data. */
  flight: FlightDetail | null;
  /** False while the points of a synchronised tour are not on this device yet. */
  points_here: boolean;
  /** The energy estimate, computed from the body data of the account. */
  energy: TourEnergyView;
}

export type Sex = "female" | "male" | "unspecified";

/** What a person types in; the weight is the one of today. */
export interface BodyFields {
  sex: Sex;
  birth_year: number | null;
  height_cm: number | null;
  bike_kg: number;
  weight_kg: number | null;
}

/** Whether the body data go to the other devices of the account. */
export type BodySync = "device_only" | "ready" | "needs_password" | "unreadable";

export interface BodyState {
  /** `null` until something was entered. */
  fields: BodyFields | null;
  /** Birth year, height and a weight are known. */
  complete: boolean;
  sync: BodySync;
}

/** `waiting`: the values get their building blocks later; `unavailable`: they never will (a bike tour without times). */
export type EnergyStatus = "value" | "no_body" | "no_model" | "waiting" | "unavailable" | "not_counted";

/** Energy above rest (net) except `gross_kcal`; kJ are the joules to show. */
export interface TourEnergyView {
  status: EnergyStatus;
  net_kcal: number | null;
  net_kj: number | null;
  gross_kcal: number | null;
  /** Net kcal per section; `null` for a rest and a section without a value. */
  sections: (number | null)[];
  partial: boolean;
  extra_load_g: number | null;
  /** The extra load can be given for this tour. */
  asks_load: boolean;
  /** The activity an extra load is preset by; null when asks_load is false. */
  load_activity: string | null;
}

export type SourceStatus =
  | { state: "connecting" }
  | { state: "active" }
  | { state: "finished" }
  | { state: "lost"; reason: string };

export type RegionState = "available" | "installed" | "update_available" | "downloading" | "not_built";

export interface RegionInfo {
  id: string;
  name: string;
  /** West, south, east, north in degrees. */
  bbox: [number, number, number, number];
  size: number;
  version: string;
  installed_version: string | null;
  state: RegionState;
  /** This device has the definition of the region and can build it. */
  buildable: boolean;
  template: MapTemplate;
  /** Regions of one group cover the same area with different templates. */
  group: string;
  /** The map, routing and search use the region; `true` for regions not installed. */
  enabled: boolean;
}

/** A GeoJSON feature collection; the typings of GeoJSON itself are not a dependency. */
export interface AirspaceCollection {
  type: "FeatureCollection";
  features: unknown[];
}

export interface AirspaceCountry {
  code: string;
  name: string;
  selected: boolean;
}

export interface AirspaceOverview {
  /** One polygon per airspace, all categories (also `other`, which is never shown). */
  geojson: AirspaceCollection;
  count: number;
  countries: AirspaceCountry[];
  /** Unix milliseconds of the last successful update. */
  loadedAtMs: number | null;
}

export interface AirspaceCountryResult {
  code: string;
  name: string;
  outcome: "updated" | "unchanged" | "failed";
  airspaces: number | null;
  error: string | null;
}

export interface AirspaceUpdate {
  results: AirspaceCountryResult[];
  overview: AirspaceOverview;
}

/** One airspace at a position, lowest first. */
export interface AirspaceHit {
  name: string;
  category: string;
  class: string;
  kind: string | null;
  lower: string;
  upper: string;
  frequency: string | null;
  station: string | null;
}

export interface RegionsOverview {
  source: string;
  catalog_error: string | null;
  regions: RegionInfo[];
  attribution: string[];
  installed_bounds: [number, number, number, number] | null;
  /** The elevation data in use, one `<id>:<sha256>` per enabled region that has any. */
  dem_regions: string[];
}

export interface RegionProgress {
  region: string;
  done: number;
  total: number;
}

/** West, south, east, north in degrees. */
export type Bbox = [number, number, number, number];

/** A region build started a step; `index` 0 means it is still being prepared. */
export interface StepProgress {
  region: string;
  step: string;
  index: number;
  total: number;
}

export interface BuildStatus {
  /** Codes of what this machine lacks for a build; empty if it can build. */
  missing: string[];
  running: StepProgress | null;
}

export interface BuildPlan {
  width_km: number;
  height_km: number;
  estimated_bytes: number;
  extracts: string[];
}

/** What a region package holds; Base builds only outdoor and urlaub. */
export type MapTemplate = "outdoor" | "urlaub" | "fliegen";

export interface BuildRequest {
  name: string | null;
  bbox: Bbox | null;
  id: string | null;
  refresh: boolean;
  /** For new regions; a defined region keeps its template. */
  template: MapTemplate | null;
}

export type Profile = "road_bike" | "trekking" | "mtb" | "longboard" | "hike" | "car" | "manual";
export type SearchCategory =
  | "fuel"
  | "groceries"
  | "food"
  | "pharmacy"
  | "lodging"
  | "camping"
  | "parking"
  | "retail"
  | "sights";

export interface SearchHit {
  kind: "place" | "street" | "poi" | "address" | "postcode";
  category: SearchCategory | null;
  /** Empty for a POI without a name. */
  name: string;
  town: string | null;
  lat: number;
  lon: number;
  distance_m: number;
  /** A place outside the radius; these come last. */
  outside: boolean;
  /** For an address: the number asked for, when only a nearby one exists. */
  asked_number: string | null;
}

export interface SearchResults {
  hits: SearchHit[];
  /** Names of the enabled regions that could not be searched. */
  unsearchable: string[];
  /** The radius the search used, after its limits. */
  radius_m: number;
}

export interface KnownPosition {
  lat: number;
  lon: number;
  age_s: number;
}

export type RouteStart = "ready" | "no_position" | "other_map";

export type RouteOptionKey = "use_hills" | "use_roads" | "avoid_bad_surfaces" | "max_hiking_difficulty";

export interface LatLon {
  lat: number;
  lon: number;
}

export interface OptionSpec {
  key: RouteOptionKey;
  min: number;
  max: number;
  default: number;
  step: number;
}

export interface ProfileInfo {
  profile: Profile;
  options: OptionSpec[];
  /** False if this build cannot compute the profile. */
  available: boolean;
}

export type RouteOptions = Partial<Record<RouteOptionKey, number | null>>;

/** How one leg (from waypoint i to i + 1) is to be found. */
export interface LegSpec {
  profile: Profile;
  options: RouteOptions;
}

export interface PlanRequest {
  waypoints: LatLon[];
  /** One less than waypoints. */
  legs: LegSpec[];
  /** Inner waypoints where a stage ends, ascending. */
  stage_ends: number[];
}

export interface ProfilePoint {
  distance_m: number;
  lat: number;
  lon: number;
  ele: number | null;
}

/** A sample of the elevation profile, with the leg it lies on. */
export interface RoutePoint extends ProfilePoint {
  leg: number;
}

export interface LegError {
  code: string;
  message: string;
}

export interface Leg {
  profile: Profile;
  options: RouteOptions;
  /** Empty if the leg failed. */
  line: LatLon[];
  distance_m: number;
  duration_s: number | null;
  ascent_m: number | null;
  descent_m: number | null;
  /** On foot the DIN walking time, otherwise the router's time. */
  time_s: number | null;
  region: string | null;
  max_mtb_scale: number | null;
  error: LegError | null;
}

export interface Stage {
  /** First and last waypoint of the stage. */
  from: number;
  to: number;
  distance_m: number;
  ascent_m: number | null;
  descent_m: number | null;
  time_s: number | null;
  profiles: Profile[];
}

export interface Totals {
  distance_m: number;
  ascent_m: number | null;
  descent_m: number | null;
  time_s: number | null;
  min_ele_m: number | null;
  max_ele_m: number | null;
  /** Legs missing from the totals because they could not be computed. */
  failed_legs: number;
}

/** The planned route of the core; `id` is `null` once it stands for no saved route. */
export interface PlannedRoute {
  id: string | null;
  plan: RoutePlan;
}

export interface RoutePlan {
  format: number;
  request: PlanRequest;
  legs: Leg[];
  elevation: RoutePoint[];
  stages: Stage[];
  total: Totals;
}

export interface RouteRecord {
  id: string;
  name: string;
  /** The profiles of the route joined by "+", e.g. "mtb+hike". */
  profile: string;
  distance_m: number;
  ascent_m: number | null;
  created_at_ms: number;
  updated_at_ms: number;
  /** Counts the changes of the route, starting at 1. */
  rev: number;
  /** Who sent it, if it was taken over from a message; empty for someone who is not among the contacts. */
  taken_from: string | null;
}

/** A private IPv4 address of this machine in the home network. */
export interface LocalAddress {
  ip: string;
  interface: string;
  prefix: number;
  /** The address the default route leaves from. */
  default_route: boolean;
}

export interface ShareStatus {
  running: boolean;
  port: number;
  /** Default route first. */
  addresses: LocalAddress[];
  /** The address the URL, QR code and firewall hint are for. */
  selected: string | null;
  url: string | null;
  qr_svg: string | null;
  firewall_hint: string | null;
  /** Whether the share starts with Base. */
  autostart: boolean;
  /** Whether devices can be paired. */
  pairing: boolean;
  /** Why not, if known. */
  transfer_error: CommandError | null;
  /** Why the start with Base failed. */
  autostart_error: CommandError | null;
}

/** What the server has of an installed region. */
export type PublishState = "not_published" | "current" | "server_older" | "server_newer";

/** Why nothing (or not everything) can be done with the server. */
export type ServerProblem = "unreachable" | "not_a_server" | "wrong_key";

export interface PublishProgress {
  region: string;
  /** "verifying": the server checks the files. */
  phase: "uploading" | "verifying";
  done: number;
  total: number;
}

/** The "Server" part of "Karten". The key itself never leaves the core. */
export interface PublishStatus {
  /** Normalised; empty if no server is set, and then everything else is empty too. */
  address: string;
  key_set: boolean;
  problem: ServerProblem | null;
  free_bytes: number | null;
  /** All installed regions, if the catalog of the server could be read. */
  regions: { id: string; state: PublishState; server_version: string | null }[];
  /** Regions the server lists that are not installed here. */
  server_only: { id: string; name: string; version: string; size: number }[];
  /** The server has accounts: Base can sign in there. */
  accounts: boolean;
  /** Regions waiting to be published, not the one running. */
  queue: string[];
  running: PublishProgress | null;
}

/** An entry of the queue ended; `error` is `null` when it was published. */
export interface PublishDone {
  region: string;
  error: CommandError | null;
}

/** What `transfer_pair_start` returns. `code` only with OUTDOOR_PAIR_CODE_COPY=1. */
export interface PairingView {
  /** Tells this code from a newer one. */
  id: number;
  /** The image comes from the core. */
  qr_svg: string;
  expires_at_ms: number;
  code: string | null;
}

export interface Device {
  id: string;
  name: string;
  paired_at_ms: number;
  last_sent_at_ms: number | null;
}

/** What `transfer:event` carries (`TransferEvent` in the core). */
export type TransferEvent =
  | { kind: "devices" }
  | { kind: "questions" }
  | {
      kind: "received";
      track_id: string;
      name: string | null;
      device: string;
      added: number;
      missing: number;
      is_new: boolean;
    }
  /** A flight was taken in. `flight` is `null` while its recording waits for "Derselbe Flug?". */
  | { kind: "flight_received"; recording: string; flight: string | null; start_ms: number; device: string }
  | { kind: "failed"; device: string; code: string };

/** A question to the user about a tour or a flight a device sent (`Question` in the core). */
export interface TransferQuestion {
  upload_id: string;
  /** The tour, or the recording of a flight. */
  tour_id: string;
  /** Name of the tour; `null` for a flight. */
  name: string | null;
  device: string;
  /** "changed": its track is another one than in Base (tours only). "deleted": it was deleted in Base. */
  kind: "changed" | "deleted";
  item: "tour" | "flight";
  /** When the deleted flight began; `null` for a tour. */
  start_ms: number | null;
}

export interface SnapshotRequest {
  path: string;
  /** Longitude, latitude and zoom to show, if given. */
  view: [number, number, number] | null;
  /** Value of the style selector to switch to, if given. */
  style: string | null;
}

export interface CommandError {
  code: string;
  message: string;
  /** With `claim_needed`: what a first sign-in would take over. */
  claim?: Claim;
  /** With `too_many_attempts`: seconds until the next try. */
  retryAfterS?: number;
  /** With `book_too_long`, `calendar_too_long` and `review_too_long`: the most characters there may be. */
  most?: number;
  /** With `review_nothing`: what may be why, in German for the user. */
  reasons?: string[];
}

/** Entries on this computer that belong to no account. */
export interface OwnedCounts {
  tours: number;
  routes: number;
  flights: number;
  gear: number;
  modules: number;
}

/** What a first sign-in would take over. */
export interface Claim extends OwnedCounts {
  /** Photo folders. */
  folders: number;
  /** Named persons. */
  persons: number;
  calendars: number;
  /** Birthdays and other days for calendars. */
  own_days: number;
  /** The list of these days cannot be read: nobody knows how many there are. */
  days_unread: boolean;
  /** Reviews of a year. */
  reviews: number;
}

export type SessionState = "no_accounts" | "signed_out" | "signed_in";

export interface AccountInfo {
  user_id: string;
  login: string;
  display: string;
  /** The address of the server the account belongs to. */
  server: string;
  /** This computer still has its access to the server. */
  connected: boolean;
  /** When the account was last opened on this computer, in any way. */
  last_login_at: number | null;
}

/** What `account_overview` returns and `account-changed` carries. */
export interface AccountOverview {
  state: SessionState;
  current: AccountInfo | null;
  /** All accounts on this computer, the first added first. */
  accounts: AccountInfo[];
  /** What a first sign-in would take over; `null` if nothing. */
  unowned: OwnedCounts | null;
  /** The address accounts use (scheme and host); empty if none is set. */
  server: string;
}

/** How `account_unlock` opened the account. */
export type Unlocked = "online" | "offline" | "other_server";

export type AppKind = "base" | "trail" | "sky";

export interface AccountDevice {
  id: string;
  name: string;
  app: AppKind;
  created_at_ms: number;
  last_seen_ms: number;
  /** This computer. */
  current: boolean;
}

export type SyncPhase = "off" | "idle" | "running" | "retrying";

export type SyncProblem =
  | "unreachable"
  | "not_a_server"
  | "no_sync"
  | "no_server_address"
  | "other_server"
  | "signed_out"
  | "disabled"
  | "clock"
  | "server_full"
  | "device_full"
  | "unsupported"
  | "internal";

/** What is still to be done; the fields are snake_case as the core sends them. */
export interface SyncBacklog {
  /** Changes not at the server yet. */
  entries: number;
  uploads: number;
  downloads: number;
  /** Files no device has uploaded yet. */
  elsewhere: number;
  problems: number;
}

/** What `sync_status` returns and `sync:status` carries. */
export interface SyncStatus {
  phase: SyncPhase;
  /** When the last round ended well. */
  last_ok_ms: number | null;
  /** The problem of the last round. */
  problem: SyncProblem | null;
  backlog: SyncBacklog;
  /** Files that wait for Wi-Fi; never in Base. */
  held_back: number;
}

export type SyncState = "synced" | "waiting" | "incomplete" | "error";

/** The state of each tour, flight and route of the open account, by its id. */
export type SyncStates = Record<string, SyncState>;

/** What of the open account is not at the server yet. */
export interface Unsynced {
  tours: number;
  media: number;
  routes: number;
  flights: number;
  /** Gear, packing modules and packing lists changed since the server last had them. */
  gear: number;
  modules: number;
  lists: number;
  /** The body data here are not safely at the server (changed, no key here, or the server's entry is of another key). */
  body: boolean;
}

/** "Gerät hinzufügen": the QR code of the link, the code to type, and how long it holds. */
export interface DeviceCode {
  svg: string;
  /** `XXXX-XXXX-XXXX`. */
  code: string;
  expiresInS: number;
}

export const api = {
  recordingStart: (activity: Activity) => invoke<RecordingStatus>("recording_start", { activity }),
  recordingPause: () => invoke<RecordingStatus>("recording_pause"),
  recordingResume: () => invoke<RecordingStatus>("recording_resume"),
  recordingStop: () => invoke<TrackRecord | null>("recording_stop"),
  recordingState: () => invoke<RecordingState>("recording_state"),
  recordingContinueInterrupted: () => invoke<RecordingState>("recording_continue_interrupted"),
  recordingFinishInterrupted: () => invoke<TrackRecord | null>("recording_finish_interrupted"),

  tracksList: () => invoke<TrackRecord[]>("tracks_list"),
  trackDetail: (id: string) => invoke<TrackDetail>("track_detail", { id }),
  /** Ground elevation below each point of the flight's profile, same order; null without data. */
  flightGround: (id: string) => invoke<(number | null)[]>("flight_ground", { id }),
  trackRename: (id: string, name: string) => invoke<void>("track_rename", { id, name }),
  /** Gives every section but the rests this sport; the values are computed anew. */
  trackSetActivity: (id: string, activity: Activity) => invoke<TrackDetail>("track_set_activity", { id, activity }),
  trackSetExtraLoad: (id: string, grams: number | null) =>
    invoke<TrackDetail>("track_set_extra_load", { id, grams }),
  bodyState: () => invoke<BodyState>("body_state"),
  /** `todayStartMs`: local midnight of today. Errors keep their code (`body_height`, `body_weight`, …). */
  bodySave: (fields: BodyFields, todayStartMs: number) =>
    invoke<BodyState>("body_save", { fields, todayStartMs }),
  bodyGivePassword: (password: string) => invoke<BodyState>("body_give_password", { password }),
  trackSetSectionActivity: (id: string, index: number, activity: Activity) =>
    invoke<TrackDetail>("track_set_section_activity", { id, index, activity }),
  /** Judges the pace of all tours; changes nothing. `account`, here and in the next three, as in `trackImportGpx`. */
  toursCheck: (account: string | null) => invoke<TourCheck>("tours_check", { account }),
  /** `day`: `YYYY-MM-DD`; `null`: there are no longboard tours. */
  toursLongboardSince: (day: string | null, account: string | null) =>
    invoke<void>("tours_longboard_since", { day, account }),
  /** These tours are no suspects any more. */
  toursFine: (ids: string[], account: string | null) => invoke<void>("tours_fine", { ids, account }),
  /** Like `trackSetActivity` for many tours; one that cannot be changed is counted, and the others go on. */
  toursSetActivity: (ids: string[], activity: Activity, account: string | null) =>
    invoke<SportsChanged>("tours_set_activity", { ids, activity, account }),
  /** Whether a tour taken over from a message counts in statistics and records. */
  trackSetCounts: (track: string, counts: boolean) => invoke<void>("track_set_counts", { track, counts }),
  trackDelete: (id: string) => invoke<void>("track_delete", { id }),
  /**
   * Without `activity` the file must name one (`activity_required`). Afterwards `refreshTourValues` is due, once for
   * all files. `account`, here and in the other imports: the user the import began with, `null` without accounts;
   * with another one open by now nothing happens (`account_changed`).
   */
  trackImportGpx: (path: string, activity: Activity | null, mode: ImportMode, account: string | null) =>
    invoke<GpxImport>("track_import_gpx", { path, activity, mode, account }),
  tourImport: (path: string, mode: ImportMode, account: string | null) =>
    invoke<TourImport>("tour_import", { path, mode, account }),
  /** `localOffsetMin`: minutes east of UTC of this computer at the track's start, for EXIF times without offset. */
  tourAddPhotos: (track: string, paths: string[], localOffsetMin: number, account: string | null) =>
    invoke<AddedPhotos>("tour_add_photos", { track, paths, localOffsetMin, account }),
  noteAdd: (track: string, section: number | null, text: string) =>
    invoke<MediaDetail>("note_add", { track, section, text }),
  mediaSetText: (id: string, text: string) => invoke<MediaDetail>("media_set_text", { id, text }),
  mediaDelete: (id: string) => invoke<void>("media_delete", { id }),
  mediaDeleteAudio: (id: string) => invoke<MediaDetail>("media_delete_audio", { id }),
  whisperStatus: () => invoke<WhisperStatus>("whisper_status"),
  /** From now on close requests come as `onCloseRequest` and need an answer. */
  closeWatched: () => invoke<void>("close_watched"),
  /** Answers a close request; without an answer the window closes after a while (close.rs). */
  closeAnswer: (request: number, keep: boolean) => invoke<void>("close_answer", { request, keep }),
  /** Resolves with whether the model is there afterwards (`false`: cancelled). */
  whisperDownloadModel: () => invoke<boolean>("whisper_download_model"),
  whisperCancel: () => invoke<void>("whisper_cancel"),
  whisperSetLanguage: (language: SpeechLanguage) => invoke<void>("whisper_set_language", { language }),
  mediaTranscribe: (id: string) => invoke<MediaDetail>("media_transcribe", { id }),
  trackExportGpx: (id: string, path: string) => invoke<void>("track_export_gpx", { id, path }),

  toursOverview: () => invoke<ToursOverview>("tours_overview"),
  tourStatistics: (query: StatsQuery) => invoke<TourStatistics>("tour_statistics", { query }),
  flightStatistics: (query: StatsQuery) => invoke<FlightStatistics>("flight_statistics", { query }),
  statisticsExtent: () => invoke<StatisticsExtent>("statistics_extent"),
  /** Brings the stored values of tours up to date in the background; returns at once. */
  refreshTourValues: () => invoke<void>("refresh_tour_values"),
  /** Adds a flight without a track; resolves with its id. */
  flightAdd: (hand: HandTime) => invoke<string>("flight_add", { hand }),
  flightChange: (id: string, change: FlightChange) => invoke<void>("flight_change", { id, change }),
  flightSetStartValue: (value: StartValue) => invoke<void>("flight_set_start_value", { value }),
  flightImport: (path: string, mode: FlightMode, account: string | null) =>
    invoke<FlightImport>("flight_import", { path, mode, account }),
  /** Saves the original file of the chosen recording. */
  flightExportIgc: (id: string, path: string) => invoke<void>("flight_export_igc", { id, path }),
  /** Resolves with the flight the recording is in now. */
  flightAnswer: (recording: string, flight: string, same: boolean) =>
    invoke<string>("flight_answer", { recording, flight, same }),
  flightChoose: (flight: string, recording: string) => invoke<void>("flight_choose", { flight, recording }),
  /** Resolves with the new flight. */
  flightDetach: (flight: string, recording: string) => invoke<string>("flight_detach", { flight, recording }),
  /** `times`: takeoff and landing; `null` goes back to the detected ones. */
  flightSetTimes: (flight: string, recording: string, times: [number, number] | null) =>
    invoke<void>("flight_set_times", { flight, recording, times }),
  flightConfirm: (flight: string) => invoke<void>("flight_confirm", { flight }),

  locationStartReplay: (path: string, speed: number) => invoke<void>("location_start_replay", { path, speed }),
  locationStartGpsd: () => invoke<void>("location_start_gpsd", { address: null }),
  locationStop: () => invoke<void>("location_stop"),

  airspaceOverview: () => invoke<AirspaceOverview>("airspace_overview"),
  airspaceUpdate: (countries: string[]) => invoke<AirspaceUpdate>("airspace_update", { countries }),
  airspacesAt: (latitude: number, longitude: number) => invoke<AirspaceHit[]>("airspaces_at", { latitude, longitude }),

  regionsOverview: () => invoke<RegionsOverview>("regions_overview"),
  regionsSetSource: (source: string) => invoke<void>("regions_set_source", { source }),
  regionInstall: (id: string) => invoke<unknown>("region_install", { id }),
  regionCancel: (id: string) => invoke<void>("region_cancel", { id }),
  regionDelete: (id: string) => invoke<void>("region_delete", { id }),
  regionSetEnabled: (id: string, enabled: boolean) => invoke<void>("region_set_enabled", { id, enabled }),
  regionBuildCheck: () => invoke<BuildStatus>("region_build_check"),
  regionBuildPlan: (bbox: Bbox, template: MapTemplate) =>
    invoke<BuildPlan>("region_build_plan", { bbox, template }),
  regionBuildStart: (request: BuildRequest) => invoke<unknown>("region_build_start", { ...request }),
  regionBuildCancel: () => invoke<void>("region_build_cancel"),

  searchText: (text: string, near: LatLon, radiusM: number, limit: number) =>
    invoke<SearchResults>("search_text", { text, near, radiusM, limit }),
  searchCategory: (category: SearchCategory, near: LatLon, radiusM: number, limit: number) =>
    invoke<SearchResults>("search_category", { category, near, radiusM, limit }),
  routeStartCheck: (position: KnownPosition | null, target: LatLon) =>
    invoke<RouteStart>("route_start_check", { position, target }),
  routeIsUnsaved: (request: PlanRequest) => invoke<boolean>("route_is_unsaved", { request }),

  routeProfiles: () => invoke<ProfileInfo[]>("route_profiles"),
  routePlan: (request: PlanRequest) => invoke<RoutePlan>("route_plan", { request }),
  /** No plan (fewer than two points); "save" still overwrites the loaded route. */
  routeClear: () => invoke<void>("route_clear"),
  /** Starts afresh: the next "save" stores a new route. */
  routeNew: () => invoke<void>("route_new"),
  /**
   * Overwrites the route loaded or saved last; otherwise stores a new one.
   * `request` is the route on the page; if the core plans another one,
   * nothing is written and the error code is `route_not_shown`. `over` is
   * the saved route the page stands for (`null`: none); if the core has
   * another one loaded, it overwrites none and stores a new route.
   */
  routeSave: (name: string, request: PlanRequest, over: string | null) =>
    invoke<RouteRecord>("route_save", { name, request, over }),
  routeSaveNew: (name: string, request: PlanRequest) => invoke<RouteRecord>("route_save_new", { name, request }),
  routesList: () => invoke<RouteRecord[]>("routes_list"),
  routeLoad: (id: string) => invoke<RoutePlan>("route_load", { id }),
  routeDelete: (id: string) => invoke<void>("route_delete", { id }),
  /** The saved route the core's plan stands for; unlike `routePlanned`, it does not count as seeing the plan. */
  routeLoaded: () => invoke<string | null>("route_loaded"),
  /**
   * The route the core plans now, and the saved one it stands for; `null` if
   * none is planned. Reading it tells the core that the screen shows it:
   * call it only to show it.
   */
  routePlanned: () => invoke<PlannedRoute | null>("route_planned"),
  /** The planned route stays, but no longer stands for a saved one: "save" stores a new route. */
  routeDetach: () => invoke<void>("route_detach"),
  routeExportGpx: (name: string, path: string) => invoke<void>("route_export_gpx", { name, path }),

  shareStatus: () => invoke<ShareStatus>("share_status"),
  /** Starts the share (stores a changed port); while it runs, only picks the address shown. */
  shareStart: (port: number, ip: string | null) => invoke<ShareStatus>("share_start", { port, ip }),
  shareStop: () => invoke<void>("share_stop"),
  /** Only stores the setting; neither starts nor stops the share. */
  shareSetAutostart: (on: boolean) => invoke<void>("share_set_autostart", { on }),

  /** Asks the server; takes up to about 5 s when it cannot be reached. */
  publishOverview: () => invoke<PublishStatus>("publish_overview"),
  /** Stores both and asks the server; an empty key keeps the stored one. */
  publishSetTarget: (address: string, key: string) => invoke<PublishStatus>("publish_set_target", { address, key }),
  /** Queues the region and returns at once; `publish:done` tells how it ended. */
  publishStart: (id: string, replaceNewer: boolean) => invoke<void>("publish_start", { id, replaceNewer }),
  publishCancel: (id: string) => invoke<void>("publish_cancel", { id }),
  /** Takes the region off the server; the region in Base stays. */
  publishRemove: (id: string) => invoke<void>("publish_remove", { id }),

  transferPairStart: () => invoke<PairingView>("transfer_pair_start"),
  /** Closes the code `id`, or, without one, whatever is open. */
  transferPairClose: (id: number | null) => invoke<void>("transfer_pair_close", { id }),
  /** The name of the device paired with the code `id`, if one was. */
  transferPairCheck: (id: number) => invoke<string | null>("transfer_pair_check", { id }),
  transferDevices: () => invoke<Device[]>("transfer_devices"),
  transferDeviceRemove: (id: string) => invoke<void>("transfer_device_remove", { id }),
  /** The questions that wait for an answer; none if tours cannot be received. */
  transferQuestions: () => invoke<TransferQuestion[]>("transfer_questions"),
  /** Returns once the answer is stored; "yes" is carried out afterwards. */
  transferAnswer: (uploadId: string, yes: boolean) => invoke<void>("transfer_answer", { uploadId, yes }),

  accountOverview: () => invoke<AccountOverview>("account_overview"),
  /** Stores the address of "Verbindungen → Server"; returns it as accounts use it. Sends no event. */
  accountSetServer: (address: string) => invoke<string>("account_set_server", { address }),
  accountSignIn: (login: string, password: string, claim: boolean) =>
    invoke<AccountInfo>("account_sign_in", { login, password, claim }),
  accountRedeemInvite: (code: string, password: string, claim: boolean) =>
    invoke<AccountInfo>("account_redeem_invite", { code, password, claim }),
  accountUnlock: (userId: string, password: string) => invoke<Unlocked>("account_unlock", { userId, password }),
  /** The page must save what it holds back first, as before closing. */
  accountLock: () => invoke<void>("account_lock"),
  accountDevices: () => invoke<AccountDevice[]>("account_devices"),
  accountRemoveDevice: (deviceId: string) => invoke<void>("account_remove_device", { deviceId }),
  accountDeviceCode: () => invoke<DeviceCode>("account_device_code"),
  accountChangePassword: (old: string, next: string) =>
    invoke<void>("account_change_password", { old, new: next }),
  /** Checks the password, then removes the open account from this computer; `account-changed` follows. */
  accountRemove: (password: string) => invoke<void>("account_remove", { password }),
  /** What of the open account is not at the server yet; `not_signed_in` without one. */
  accountUnsynced: () => invoke<Unsynced>("account_unsynced"),

  syncStatus: () => invoke<SyncStatus>("sync_status"),
  /** A round as soon as possible; also tries failed files again. */
  syncNow: () => invoke<void>("sync_now"),
  syncStates: () => invoke<SyncStates>("sync_states"),

  snapshotRequest: () => invoke<SnapshotRequest | null>("snapshot_request"),
  snapshotSave: (png: number[]) => invoke<void>("snapshot_save", { png }),
  probeEnabled: () => invoke<boolean>("probe_enabled"),
  probeReport: (report: unknown) => invoke<void>("probe_report", { report }),
  log: (level: "info" | "error", message: string) => void invoke("ui_log", { level, message }),
};

/**
 * Messages: the core checks text and contact and refuses with `message_text` or `no_such_contact`. With an attachment
 * `text` may be empty. What is sent or looked at but not on this device: `attachment_not_here`.
 */
export const messages = {
  contacts: () => invoke<Contact[]>("message_contacts"),
  chats: () => invoke<ChatSummary[]>("message_chats"),
  list: (peer: string) => invoke<MessageView[]>("message_list", { peer }),
  send: (peer: string, text: string) => invoke<string>("message_send", { peer, text }),
  markRead: (peer: string) => invoke<void>("message_mark_read", { peer }),
  delete: (id: string) => invoke<void>("message_delete", { id }),
  clear: (peer: string) => invoke<void>("message_clear", { peer }),
  retry: (id: string) => invoke<void>("message_retry", { id }),
  unread: () => invoke<number>("message_unread"),
  /** The picture at `path`: `not_a_picture`, `picture_tool` (no ffmpeg), `attachment_too_large`. */
  sendPicture: (peer: string, path: string, text: string) =>
    invoke<string>("message_send_picture", { peer, path, text }),
  /** The photo `media` of a tour. */
  sendPhoto: (peer: string, media: string, text: string) =>
    invoke<string>("message_send_photo", { peer, media, text }),
  sendPoint: (peer: string, point: PlacePoint, text: string) =>
    invoke<string>("message_send_point", { peer, point, text }),
  sendRoute: (peer: string, route: string, text: string) =>
    invoke<string>("message_send_route", { peer, route, text }),
  sendTour: (peer: string, track: string, withMedia: boolean, text: string) =>
    invoke<SentTourMessage>("message_send_tour", { peer, track, withMedia, text }),
  /** Fetches the files of a message that are not here, also those that failed. */
  fetch: (id: string) => invoke<void>("message_fetch", { id }),
  /** The tour or route in a message, to be looked at: `attachment_not_here`, `attachment_damaged`. */
  tour: (id: string) => invoke<TourPreview>("message_tour", { id }),
  route: (id: string) => invoke<RoutePlan>("message_route", { id }),
  /** Makes the tour or route in a message an own one; again later adds photos and notes that were missing. */
  takeOver: (id: string) => invoke<TakenOver>("message_take_over", { id }),
  /** Whether this device sends pictures in full size. */
  fullPictures: () => invoke<boolean>("message_full_pictures"),
  setFullPictures: (on: boolean) => invoke<void>("message_set_full_pictures", { on }),
};

/** Where somebody is who sends the live position to the open account; its times are by the clock of this computer. */
export interface LivePosition {
  /** The id of the contact. */
  user: string;
  /** Empty for someone who is not among the contacts. */
  name: string;
  lat: number;
  lon: number;
  accuracy_m: number | null;
  course_deg: number | null;
  at_ms: number;
  /** `null`: until it is stopped. */
  until_ms: number | null;
}

/** The live positions of others; `events.onLivePositions` tells when they changed. */
export const live = {
  positions: () => invoke<LivePosition[]>("live_positions"),
  /** Whether the server is asked for them. */
  watch: (on: boolean) => invoke<void>("live_watch", { on }),
};

/** Gear and packing modules; the core checks the input and refuses with a `pack_*` code. */
export const pack = {
  overview: () => invoke<PackOverview>("pack_overview"),
  /** Resolves with the id of the new gear. */
  addGear: (input: GearInput) => invoke<string>("add_gear", { input }),
  updateGear: (id: string, input: GearInput) => invoke<void>("update_gear", { id, input }),
  deleteGear: (id: string) => invoke<void>("delete_gear", { id }),
  /** Resolves with the id of the new module. */
  addModule: (input: ModuleInput) => invoke<string>("add_module", { input }),
  updateModule: (id: string, input: ModuleInput) => invoke<void>("update_module", { id, input }),
  deleteModule: (id: string) => invoke<void>("delete_module", { id }),
};

/** Every step answers with the new list; the page keeps no copy of its own. */
export const packList = {
  get: (route: string) => invoke<PackListView>("pack_list", { route }),
  setLength: (route: string, length: TourLength) => invoke<PackListView>("pack_set_length", { route, length }),
  setSport: (route: string, sport: PackSport, on: boolean) =>
    invoke<PackListView>("pack_set_sport", { route, sport, on }),
  setModule: (route: string, module: string, on: boolean) =>
    invoke<PackListView>("pack_set_module", { route, module, on }),
  setChecked: (route: string, gear: string, checked: boolean) =>
    invoke<PackListView>("pack_set_checked", { route, gear, checked }),
  resetChecks: (route: string) => invoke<PackListView>("pack_reset_checks", { route }),
  removeItem: (route: string, gear: string) => invoke<PackListView>("pack_remove_item", { route, gear }),
  restoreItem: (route: string, gear: string) => invoke<PackListView>("pack_restore_item", { route, gear }),
  addItem: (route: string, gear: string, count: number) =>
    invoke<PackListView>("pack_add_item", { route, gear, count }),
  deleteList: (route: string) => invoke<PackListView>("pack_delete_list", { route }),
};

/** `stopped`: by the user or the end of Base; `null`: not known, see `unread`. */
export type BookStage = "finished" | "stopped" | "model_gone" | "failed" | null;

export interface BookEntry {
  id: string;
  /** Empty while the book has none yet. */
  title: string;
  period: string;
  pages: number;
  /** The key of the picture of its cover, for `bookPartUrl`. */
  cover: string | null;
  stage: BookStage;
  created_ms: number | null;
  /** Why it cannot be read, if so; `newer`: it is healthy, a newer Base made it. */
  unread: "damaged" | "newer" | null;
}

/** How far the book being made is; `total` 0: not known yet. */
export interface RunningBook {
  book: string;
  stage: "speech" | "photos" | "judge" | "captions" | "texts" | "pages";
  done: number;
  total: number;
}

export interface BooksOverview {
  books: BookEntry[];
  running: RunningBook | null;
}

export type BookAmount = "short" | "normal" | "many";

/** What a book is made of; `title` `null`: a model or Base finds one. */
export interface BookOrder {
  tours: string[];
  other_days: boolean;
  amount: BookAmount;
  title: string | null;
}

interface ByRole<T> {
  judge: T;
  writer: T;
}

export interface BookModels {
  address: string;
  chosen: ByRole<string | null>;
  /** Those Base takes where nothing is chosen. */
  suggested: ByRole<string | null>;
  /** Those a book would be made with. */
  used: ByRole<string | null>;
  choices: ByRole<{ name: string; size: number }[]>;
  problem: "ollama_silent" | "ollama_old" | "ollama_error" | "not_here" | "model_missing" | "no_model" | null;
}

/** What a book of some tours would be made of. */
export interface BookCheck {
  /** Without those of other days. */
  photos: number;
  other_days: number;
  notes: number;
  /** Voice notes without a text. */
  untranscribed: number;
  speech_ready: boolean;
  /** The one a book gets without a model. */
  title: string;
  models: BookModels;
}

/** What can be clicked on a part of a book; in millimetres from its upper left corner. */
export type Spot = { x: number; y: number; w: number; h: number } & (
  | { kind: "photo" | "caption" | "cover"; photo: string }
  | { kind: "day_text" | "quote" | "second"; day: number }
  | { kind: "title" }
);

/** The front, a spread or the back of a book; its place in the list is the one for `bookPartUrl`. */
export interface BookPart {
  /** Changes with what the part shows. */
  key: string;
  left_out: boolean;
  spots: Spot[];
  /** How many layouts there are to choose from; 0 where there is no day. */
  layouts: number;
  layout_edited: boolean;
  /** The photo of each place, also one left out; not that of the cover. */
  photos: { photo: string; suggested: string }[];
  /** The texts that belong here but for the captions, also without words or without a place on the page. */
  texts: BookText[];
}

/** Names a text of a book; days as in `OpenBook.days`. */
export type BookText = "Title" | { Caption: string } | { DayText: number } | { Quote: { day: number; second: boolean } };

/** The centre of what is shown of a photo, 0 to 1. */
export interface Crop {
  x: number;
  y: number;
}

/** One change of a finished book; `null`: back to what was suggested, an empty text: none. Spread `i` is `parts[i + 1]`. */
export type BookEdit =
  | { Title: string | null }
  | { Cover: string | null }
  | { Caption: { photo: string; text: string | null } }
  | { DayText: { day: number; text: string | null } }
  | { Quote: { day: number; second: boolean; text: string | null } }
  /** What the model wrote is taken over, so that it does not count as words of the user. */
  | { Take: { which: BookText; text: string } }
  | { Crop: { photo: string; crop: Crop | null } }
  | { Replace: { spread: number; photo: string; with: string | null } }
  | { LeaveOut: { spread: number; photo: string; out: boolean } }
  /** `next` false: back to the suggested one. */
  | { Layout: { spread: number; next: boolean } }
  | { LeaveOutSpread: { spread: number; out: boolean } };

/** Shown is `edited ?? suggested`; `by_model`: `edited` was taken over from the model. */
export interface TextForm {
  suggested: string;
  edited: string | null;
  by_model: boolean;
}

export interface BookPhoto {
  /** In pixels. */
  width: number;
  height: number;
  /** Milliseconds, as a clock on the spot showed them. */
  taken: number | null;
  caption: TextForm;
  crop: Crop;
  crop_edited: boolean;
  left_out: boolean;
}

/** What can take the place of a photo. */
export interface BookCandidates {
  photos: BookCandidate[];
  /** How many more there were that day which are not in Base any more. */
  gone: number;
  /** Why nobody can tell which are unfit; then all are that the book does not show. */
  unread: string | null;
}

export interface BookCandidate {
  photo: string;
  /** Seen on a page that is not left out. */
  used: boolean;
  taken: number | null;
  /** The book has a copy; else the tour has it. */
  in_book: boolean;
  /** Unsuitable for a book, as the model or its words tell: shown only when a search finds it. */
  unfit: boolean;
}

export interface OpenBook {
  entry: BookEntry;
  order: BookOrder;
  /** Sentences of the core: what is not in the book, or why it is not finished. */
  remarks: string[];
  /** The place of a map in a book, in millimetres. */
  map_place: { width: number; height: number };
  /** In reading order; none while the book is not finished. */
  parts: BookPart[];
  /** The ways no map was drawn for yet. */
  maps: { route: number; line: Line }[];
  title: TextForm;
  cover: { photo: string | null; suggested: string | null };
  /** All the book knows, also those replaced or left out. */
  photos: Record<string, BookPhoto>;
  days: { heading: string; text: TextForm; quote: TextForm; second: TextForm }[];
  /** The most characters of the texts. */
  most: { title: number; caption: number; day_text: number; quote: number };
}

/** `coarse`: the photos too coarse for a good print, with the name of their day and the dpi. */
export interface SavedPdf {
  pages: number;
  coarse: [string, number][];
}

/** Photo books of the open account, or of nobody. */
export const books = {
  overview: () => invoke<BooksOverview>("books_overview"),
  check: (tours: string[]) => invoke<BookCheck>("book_check", { tours }),
  /** Returns the id at once; `books:progress` and `books:changed` tell the rest. `plain`: no model is asked. */
  create: (order: BookOrder, plain: boolean) => invoke<string>("book_create", { order, plain }),
  cancel: () => invoke<void>("book_cancel"),
  resume: (id: string, plain: boolean) => invoke<void>("book_resume", { id, plain }),
  open: (id: string) => invoke<OpenBook>("book_open", { id }),
  delete: (id: string) => invoke<void>("book_delete", { id }),
  /** Answers the changed book; `books:changed` does not follow. */
  edit: (id: string, edit: BookEdit) => invoke<OpenBook>("book_edit", { id, edit }),
  /** What can take the place of `photo` on a spread; `spread` `null`: on the cover. */
  candidates: (id: string, spread: number | null, photo: string) =>
    invoke<BookCandidates>("book_candidates", { id, spread, photo }),
  /**
   * Another text from the model, only as a proposal; `null`: it had none that is good enough. Can take minutes.
   * `wish`: what the user wants of it, at most 300 characters.
   */
  rewrite: (id: string, which: BookText, wish: string | null) => invoke<string | null>("book_rewrite", { id, which, wish }),
  /** The map of a way; `null`: none can be drawn, the line stays for good. `books:changed` does not follow. */
  setMap: (id: string, route: number, map: { jpeg: Uint8Array; credit: string } | null) =>
    invoke<void>("book_set_map", map?.jpeg ?? new Uint8Array(), {
      // A header holds ASCII only.
      headers: { book: id, route: String(route), credit: encodeURIComponent(map?.credit ?? "") },
    }),
  /** `print`: with bleed and photos in full, for a printer. */
  pdf: (id: string, print: boolean, path: string) => invoke<SavedPdf>("book_pdf", { id, print, path }),
  /** How many books go with the open account. */
  ofAccount: () => invoke<number>("books_of_account"),
  models: () => invoke<BookModels>("book_models"),
  /** Replaces all three; `null` leaves it to Base. `not_here` for an address elsewhere. */
  setModels: (address: string | null, judge: string | null, writer: string | null) =>
    invoke<void>("book_set_models", { address, judge, writer }),
};

/** Year and month, 1 to 12. */
export type YearMonth = [number, number];

export type Land =
  | "baden_wuerttemberg"
  | "bayern"
  | "berlin"
  | "brandenburg"
  | "bremen"
  | "hamburg"
  | "hessen"
  | "mecklenburg_vorpommern"
  | "niedersachsen"
  | "nordrhein_westfalen"
  | "rheinland_pfalz"
  | "saarland"
  | "sachsen"
  | "sachsen_anhalt"
  | "schleswig_holstein"
  | "thueringen";
/** Holidays of only a part of a Land. */
export type Regional = "mariae_himmelfahrt" | "friedensfest" | "fronleichnam";

/** Which holidays a calendar shows; without a Land none. */
export interface Holidays {
  land: Land | null;
  regional: Regional[];
}

/** A birthday, or a day of every year or of one. */
export type DayKind = { birthday: { born: number | null } } | "yearly" | { once: number };

/** A day somebody entered; its texts are private. */
export interface OwnDay {
  id: string;
  /** The name, for a birthday. */
  text: string;
  month: number;
  day: number;
  kind: DayKind;
}
/** One that is not stored yet gets its id there. */
export type NewDay = Omit<OwnDay, "id"> & { id?: string };

/** When the photos were taken: so many months back from today, or the first and the last year. */
export type CalendarPeriod = { months: number } | "all" | { years: [number, number] };
/** Where they come from; `folders` `null`: all. */
export interface CalendarSources {
  tours: boolean;
  folders: string[] | null;
}

/** What the form asks for. */
export interface CalendarAsked {
  order: { first: YearMonth; title: string; below: string; persons: string[]; holidays: Holidays };
  period: CalendarPeriod;
  sources: CalendarSources;
}

/** What a calendar would be made of. */
export interface CalendarCheck {
  photos: number;
  with_people: number;
  /** The months with few photos, and how many, in the order of the sheets. */
  thin: [month: number, photos: number][];
  unlabelled: number;
  /** Folders the photos are to be from that are not connected. */
  away: string[];
  models: BookModels;
}

export interface CalendarEntry {
  id: string;
  title: string;
  first: YearMonth | null;
  /** The key of the picture of its cover, for `calendarPageUrl`. */
  cover: string | null;
  stage: BookStage;
  created_ms: number | null;
  unread: "damaged" | "newer" | null;
}

export interface RunningCalendar {
  calendar: string;
  stage: "photos" | "judge" | "pages";
  done: number;
  total: number;
}

export interface DayEntry {
  day: number;
  text: string;
  /** The id of the `OwnDay`; `null`: a holiday. */
  own: string | null;
}

/** In millimetres from the upper left corner of the page. */
export interface Area {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** `photo` and `shown` `null`: empty; `from`: when the photo was taken, if that is another month than this. */
export interface CalendarField extends Area {
  photo: string | null;
  /** The pixels of the copy, and the part of it that is shown. */
  shown: { width: number; height: number; crop: Crop; crop_edited: boolean } | null;
  from: YearMonth | null;
}

/** The cover, whose `month` is `null`, or a sheet; its place in the list is the one for `calendarPageUrl`. */
export interface CalendarPage {
  name: string;
  /** Another one whenever the page looks different. */
  key: string;
  month: YearMonth | null;
  /** All is as it was made, but for the title; `null`: nobody knows, and it cannot be put back. */
  as_proposed: boolean | null;
  /** There is another cut for as many photos, or another colour. */
  other_cut: boolean;
  other_colour: boolean;
  fields: CalendarField[];
  entries: DayEntry[];
  /** The dpi of the photos too coarse for a good print. */
  coarse: number[];
  /** Entries that are not on the sheet, as there is no room or the font lacks letters. */
  no_room: (DayEntry & { why: "no_room" | "no_letters" })[];
}

export interface MadeCalendar {
  title: string;
  below: string;
  title_cut_off: boolean;
  below_cut_off: boolean;
  /** Where they stand on the cover; `null`: there are none. */
  title_at: Area | null;
  below_at: Area | null;
  size: { width: number; height: number };
  holidays: Holidays;
  /** The days it has, whatever the list says by now, and the ids of those it does not show. */
  own: OwnDay[];
  hidden: string[];
  /** The list says something else by now. */
  days_changed: boolean;
  /** A code, if the list cannot be read. */
  days_unread: string | null;
  pages: CalendarPage[];
}

export interface OpenCalendar {
  entry: CalendarEntry;
  asked: CalendarAsked;
  /** Sentences of the core: what is missing, or why it is not finished. */
  remarks: string[];
  /** A change can be taken back. */
  undo: boolean;
  /** `null` while it is not finished. */
  made: MadeCalendar | null;
}

/** A page as the changes name it; sheet 0 is `pages[1]`. */
export type CalendarPageName = "cover" | { month: number };

/** One change of a finished calendar. `seen`: the photo that was in sight there, `null` for an empty field. */
export type CalendarEdit =
  | { title: string }
  | { below: string }
  | { cover_photo: { with: string; seen: string | null } }
  | { photo: { sheet: number; field: number; with: string; seen: string | null } }
  | { leave_out: { sheet: number; field: number; seen: string | null } }
  /** `null`: the one Base finds. */
  | { crop: { photo: string; crop: Crop | null } }
  | { count: { sheet: number; count: number } }
  | { next_cut: { sheet: number } }
  | { next_colour: { page: CalendarPageName } }
  | { as_proposed: { page: CalendarPageName } };

export interface CalendarCandidate {
  photo: string;
  /** Milliseconds, as a clock on the spot showed them; `null` without a date. */
  taken: number | null;
  /** Where it stands in the calendar: the two change places then. */
  at: { page: CalendarPageName; field: number } | null;
  /** Its small picture, for `pictureUrl`. */
  picture: { scheme: string; path: string };
}

export interface CalendarCandidates {
  /** Those kept for this month or standing on this sheet; for the cover all of the calendar. */
  kept: CalendarCandidate[];
  /** The others of the month. */
  month: CalendarCandidate[];
  /** The folders that are not connected: their photos are missing. */
  away: string[];
  /** A code: why the photos of the month cannot be read. */
  unread: string | null;
}

/** The list of days, and what the last form asked for. */
export interface CalendarPreset {
  own: NewDay[];
  /** `null`: nothing was chosen yet. */
  holidays: Holidays | null;
  period: CalendarPeriod;
  sources: CalendarSources;
}
export interface StoredPreset extends CalendarPreset {
  own: OwnDay[];
  /** The list made without an account was to become this one's, but cannot be read. */
  left_unread: boolean;
}

/** Photo calendars and the list of birthdays of the open account, or of nobody. */
export const calendars = {
  overview: () => invoke<{ calendars: CalendarEntry[]; running: RunningCalendar | null }>("calendars_overview"),
  check: (asked: CalendarAsked) => invoke<CalendarCheck>("calendar_check", { asked }),
  /** Returns the id at once; `calendars:progress` and `calendars:changed` tell the rest. `plain`: no model is asked. */
  create: (asked: CalendarAsked, plain: boolean) => invoke<string>("calendar_create", { asked, plain }),
  cancel: () => invoke<void>("calendar_cancel"),
  resume: (id: string, plain: boolean) => invoke<void>("calendar_resume", { id, plain }),
  open: (id: string) => invoke<OpenCalendar>("calendar_open", { id }),
  delete: (id: string) => invoke<void>("calendar_delete", { id }),
  /** Answers the changed calendar, as `takeDays`; `calendars:changed` does not follow. */
  setDays: (id: string, holidays: Holidays, hidden: string[]) =>
    invoke<OpenCalendar>("calendar_set_days", { id, holidays, hidden }),
  /** Takes over what changed in the list of days. */
  takeDays: (id: string) => invoke<OpenCalendar>("calendar_take_days", { id }),
  /** Answers the changed calendar. A photo from elsewhere can have another id there than here. */
  edit: (id: string, edit: CalendarEdit) => invoke<OpenCalendar>("calendar_edit", { id, edit }),
  /** Takes back the last change, of whatever kind. */
  undo: (id: string) => invoke<OpenCalendar>("calendar_undo", { id }),
  /** Answers the copy. */
  copy: (id: string, title: string) => invoke<OpenCalendar>("calendar_copy", { id, title }),
  /** `sheet` `null`: for the cover. */
  candidates: (id: string, sheet: number | null) => invoke<CalendarCandidates>("calendar_candidates", { id, sheet }),
  /** `print`: with bleed and photos in full, for a printer. */
  pdf: (id: string, print: boolean, path: string) => invoke<SavedPdf>("calendar_pdf", { id, print, path }),
  preset: () => invoke<StoredPreset>("calendar_preset"),
  /** Answers what is stored: each day once, and with an id. */
  setPreset: (preset: CalendarPreset) => invoke<StoredPreset>("calendar_set_preset", { preset }),
  /** What goes with the open account. */
  ofAccount: () => invoke<{ calendars: number; own_days: number; days_unread: boolean }>("calendars_of_account"),
};

/** What a review is about; `family` counts nothing. */
export type ReviewKind = "outdoor" | "family" | "mixed";
/** About 20, 40 or 60 pages. */
export type ReviewExtent = "short" | "normal" | "long";
/** `draft`: only its list is there, nobody asked for the book yet. */
export type ReviewStage = BookStage | "draft";

/** What the form asks for. Days are "2027-08-03", twelve months at most. */
export interface ReviewAsked {
  /** Photos of `persons` go first; empty: all count the same. `below`: the line below the title. */
  order: { from: string; to: string; kind: ReviewKind; extent: ReviewExtent; persons: string[]; title: string; below: string };
  tours: boolean;
  flights: boolean;
  /** `null`: all. */
  folders: string[] | null;
}

export interface ReviewFolder {
  id: string;
  path: string;
  photos: number;
  /** It is not connected. */
  away: boolean;
  /** All its photos count as taken outdoors, in every review. */
  always_outdoor: boolean;
}

/** What the form can offer; `years`: those with a tour, a flight or a photo. */
export interface ReviewForm {
  years: number[];
  persons: { id: string; name: string }[];
  folders: ReviewFolder[];
}

export interface ReviewEntry {
  id: string;
  title: string;
  /** These three are `null` if it cannot be read. */
  from: string | null;
  to: string | null;
  kind: ReviewKind | null;
  /** The key of the picture of its cover, for `reviewPageUrl`. */
  cover: string | null;
  /** 0 without a book. */
  pages: number;
  stage: ReviewStage;
  created_ms: number | null;
  unread: "damaged" | "newer" | null;
}

/** `photos` with `total` 0: everything is still being gathered. */
export interface RunningReview {
  review: string;
  stage: "photos" | "judge" | "texts" | "pages";
  done: number;
  total: number;
}

/** What a day without a recording is: guessed from its photos, or as the user calls it. */
export type GuessedDayKind = "ski" | "mountains" | "climbing" | "bike" | "outdoors" | "away" | "home";
/** What a day is. */
export type ReviewDayKind = { tour: Activity } | "flight" | GuessedDayKind;

export interface ReviewDay {
  date: string;
  /** "3. August" */
  when: string;
  what: ReviewDayKind;
  /** "Radtour" */
  name: string;
  /** Its kind cannot be changed. */
  recorded: boolean;
  /** Outdoors, and no recording covers it. */
  unrecorded: boolean;
  tours: string[];
  values: string;
  /** The last day of a tour over several days that begins on it. */
  until: string | null;
  /** A tour goes on that began on a day before. */
  goes_on: boolean;
  photos: number;
  /** Another one whenever these are other photos; empty without any. */
  photos_key: string;
  /** Those of them that are not to be in the book. */
  photos_without: string[];
  ticked: boolean;
}

export interface ReviewChapter {
  id: string;
  kind: "journey" | "group" | { month: { year: number; month: number } };
  /** As it will be printed. */
  title: string;
  own_title: boolean;
  keywords: string;
  ticked: boolean;
  /** "3. – 8. August" */
  when: string;
  /** "4 Touren · 42 km"; empty without any. */
  values: string;
  photos: number;
  days: ReviewDay[];
}

/** The list a book is made from. */
export interface ReviewList {
  /** In the order of time. */
  chapters: ReviewChapter[];
  /** Recordings without pages of their own; `null`: none, and always for the family. */
  between: { ticked: boolean; values: string; recordings: (ReviewDay & { id: string })[] } | null;
  /** Days that are in no chapter. */
  loose: ReviewDay[];
  /** `chapter`: where it goes back to, if that is still there. */
  left_out: (ReviewDay & { chapter: string | null })[];
  /** What the user should know, in German. */
  hints: string[];
  /** About how many the book will have. */
  pages: number;
  /** Tours whose pace does not fit their sport. */
  suspects: number;
  /** Tours or photos changed since the list was made. */
  outdated: boolean;
}

/** Where a day of a list is: in a chapter, a recording in between, or a day in no chapter. */
export type ReviewAt = { day: { chapter: string; date: string } } | { between: string } | { loose: string };

/** A row with photos; `left_out`: its place there. */
export type ReviewRow = ReviewAt | { left_out: number };

/** A photo of a row. */
export interface DayPhoto extends LibraryHit {
  /** "2027-08-03" */
  day: string;
  /** "14:05"; `null` if only the day is known. */
  clock: string | null;
}

/** One change of the list, see `review/edit.rs`. */
export type ReviewEdit =
  | { tick_chapter: { chapter: string; on: boolean } }
  | { tick_day: { chapter: string; date: string; on: boolean } }
  | { tick_between: boolean }
  /** Empty: as proposed again. */
  | { title: { chapter: string; title: string } }
  | { keywords: { chapter: string; keywords: string } }
  /** Only of a day nobody recorded. */
  | { kind: { chapter: string; date: string; what: GuessedDayKind } }
  /** `to` `null`: a chapter of its own. */
  | { move: { from: ReviewAt; to: string | null } }
  /** `chapter` takes all days of the next one in the list. */
  | { join: { chapter: string } }
  /** `from` is the first day of the new one. */
  | { split: { chapter: string; from: string } }
  | { leave_out_chapter: { chapter: string } }
  | { leave_out: ReviewAt }
  /** Its place in `left_out`. */
  | { take_back: { at: number } }
  /** Whether a photo of this row may be in the book. */
  | { photo: { at: ReviewRow; photo: string; on: boolean } };

/** The pages the user can hide. */
export type OptionalReviewPage = "numbers" | "map" | "closing";
/** A page as the changes name it; chapters and the pages for photos of each count from 0. */
export type ReviewPageName = "cover" | OptionalReviewPage | { opener: number } | { photos: [chapter: number, page: number] };

/** `photo` and `shown` `null`: empty. */
export interface ReviewField extends Area {
  photo: string | null;
  /** The pixels of the copy, and the part of it that is shown. */
  shown: CalendarField["shown"];
}

/** A text that can be changed there. */
export interface ReviewText {
  /** `below`: the line below the title of the book; `title` and `text`: of the chapter, but for the cover. */
  what: "title" | "below" | "text" | "place";
  /** As it is printed. */
  text: string;
  /** The user wrote it. */
  own: boolean;
  /** What it was before; `null`: nobody knows. */
  proposed: string | null;
  /** Too long for the page, where it ends in "…". */
  cut_off: boolean;
}

/** Its place in the list is the one for `reviewPageUrl`. */
export interface ReviewPage {
  /** Stays when other pages come and go: "c2-p1". */
  id: string;
  /** What changes name it by; others coming and going move it. */
  page: ReviewPageName;
  /** "Deckblatt" */
  name: string;
  /** Another one whenever the page looks different. */
  key: string;
  fields: ReviewField[];
  /** It has no field, but takes a photo: as field 0, with `seen` `null`. */
  takes_photo: boolean;
  texts: ReviewText[];
  /** What stands below the photos; `null`: nothing can. */
  strip: { date: string; place: string; values: string } | null;
  actions: {
    /** How many fields it has, 1 to 4; `null`: that cannot be chosen. */
    count: number | null;
    /** There is another cut for as many photos, or another colour. */
    other_cut: boolean;
    other_colour: boolean;
    /** All but the texts is as it was made; `null`: nobody knows, and it cannot be put back. */
    as_proposed: boolean | null;
    remove: boolean;
    /** For `insert_page`, to come behind this one; `null`: none can. */
    insert: { chapter: number; after: number | null } | null;
  };
  /** A page for photos without one: the PDF leaves it out. */
  empty: boolean;
  /** The dpi of the photos too coarse for a good print. */
  coarse: number[];
}

export interface MadeReview {
  /** In millimetres. */
  size: { width: number; height: number };
  pages: ReviewPage[];
  /** Empty pages a print has at its end. */
  blank_pages: number;
  /** Those this book has something for; a hidden one is not in `pages`. */
  optional: { page: OptionalReviewPage; name: string; hidden: boolean }[];
  /** Nobody knows any more how it was made: nothing can be put back. */
  proposal_lost: boolean;
}

/** One change of a finished review. `seen`: the photo that was in sight there, `null` for an empty field. */
export type ReviewChange =
  /** Empty: the one it was made with. */
  | { title: string }
  | { below: string }
  /** Empty or `null`: as it was made. */
  | { chapter_title: { chapter: number; title: string | null } }
  /** `null`: as it was made; empty: none. */
  | { chapter_text: { chapter: number; text: string | null } }
  | { place: { chapter: number; page: number; place: string | null } }
  | { photo: { page: ReviewPageName; field: number; with: string; seen: string | null } }
  /** The page has one field less then, but for the last. */
  | { leave_out: { chapter: number; page: number; field: number; seen: string | null } }
  /** `null`: the one Base finds. */
  | { crop: { photo: string; crop: Crop | null } }
  | { count: { chapter: number; page: number; count: number } }
  | { next_cut: { chapter: number; page: number } }
  /** Of the cover, or of all of the chapter. */
  | { next_colour: { page: ReviewPageName } }
  | { remove_page: { chapter: number; page: number } }
  | { insert_page: { chapter: number; after: number | null } }
  | { hide: { page: OptionalReviewPage; hidden: boolean } }
  | { as_proposed: { page: ReviewPageName } };

/** As for a calendar. */
export interface ReviewCandidate extends Omit<CalendarCandidate, "at"> {
  /** Where it stands in the book: the two change places then. */
  at: { page: ReviewPageName; field: number } | null;
}

export interface ReviewCandidates {
  /** Those kept for this chapter or standing in it; for the cover and the page of numbers all of the book. */
  kept: ReviewCandidate[];
  /** The others of the days of the chapter. */
  chapter: ReviewCandidate[];
  /** The folders that are not connected: their photos are missing in `chapter`. None for the cover and the page of numbers. */
  away: string[];
  /** A code: nobody can tell which photos are none for the book, so there are only those that stand in it. */
  unread: string | null;
}

export interface RewrittenText {
  /** `null`: none was good enough, or there is nothing to write from. */
  text: string | null;
  /** Nobody knows the names of the places near home, so one may be in the text: to be told with `reviews.text.home_unchecked`. */
  home_unchecked: boolean;
}

/** `list` and `made` are both `null` while the book is being made. */
export interface OpenReview {
  entry: ReviewEntry;
  asked: ReviewAsked;
  /** Sentences of the core: what is missing, or why it is not finished. */
  remarks: string[];
  /** `null` once there is a book. */
  list: ReviewList | null;
  /** A change of the book can be taken back. */
  undo: boolean;
  /** `null` as long as there is none. */
  made: MadeReview | null;
}

/** Another text for a chapter. */
export interface Rewritten {
  /** `null`: none was good enough, or there is nothing to write from. */
  text: string | null;
  /** The maps could not be read: nobody knows whether it names a place near home. */
  near_home_unchecked: boolean;
}

/** A core that answers only the text knows nothing of the rest. */
const rewritten = (answer: Rewritten | string | null): Rewritten =>
  answer !== null && typeof answer === "object" ? answer : { text: answer, near_home_unchecked: false };

/** Reviews of a year of the open account, or of nobody. Codes: `reviews/commands.rs`. */
export const reviews = {
  overview: () => invoke<{ reviews: ReviewEntry[]; running: RunningReview | null }>("reviews_overview"),
  form: () => invoke<ReviewForm>("review_form"),
  setOutdoor: (folder: string, on: boolean) => invoke<void>("review_set_outdoor", { folder, on }),
  /** Takes some seconds; returns the id of the new draft. */
  compose: (asked: ReviewAsked) => invoke<string>("review_compose", { asked }),
  /** With a list it takes some seconds the first time, and if tours or photos changed since. */
  open: (id: string) => invoke<OpenReview>("review_open", { id }),
  /** Those of a row that are there, in the order of time. */
  dayPhotos: (id: string, at: ReviewRow) => invoke<DayPhoto[]>("review_day_photos", { id, at }),
  /** Answers all of it, as titles of other chapters can change too. */
  edit: (id: string, edit: ReviewEdit) => invoke<OpenReview>("review_edit", { id, edit }),
  /** Makes the list from what there is now; what the user changed stays. */
  renew: (id: string) => invoke<OpenReview>("review_renew", { id }),
  /** The remarks of one, without gathering its list. */
  remarks: (id: string) => invoke<string[]>("review_remarks", { id }),
  /** Returns at once; `reviews:progress` and `reviews:changed` tell the rest. `plain`: no model is asked. */
  create: (id: string, plain: boolean) => invoke<void>("review_create", { id, plain }),
  cancel: () => invoke<void>("review_cancel"),
  /** As `create`, for one that was begun. */
  resume: (id: string, plain: boolean) => invoke<void>("review_resume", { id, plain }),
  /** Returns the id of a new draft with the list of a finished one, which stays as it is. */
  changeList: (id: string) => invoke<string>("review_change_list", { id }),
  /** Answers the changed book; `reviews:changed` does not follow. A photo from elsewhere can have another id there than here. Of a book that was made before it could be changed, the first change that brings other photos onto its pages takes some seconds; `review_values_away` while its tours have no values yet. */
  change: (id: string, edit: ReviewChange) => invoke<OpenReview>("review_change", { id, edit }),
  /** Takes back the last change of a book, of whatever kind. */
  undo: (id: string) => invoke<OpenReview>("review_undo", { id }),
  /** Answers the copy. */
  copy: (id: string, title: string) => invoke<OpenReview>("review_copy", { id, title }),
  /** For a page with a photo, or one that takes one. */
  candidates: (id: string, page: ReviewPageName) => invoke<ReviewCandidates>("review_candidates", { id, page }),
  /** Another text for a chapter, from 0, which takes a minute or so. Only proposed: `change` takes it over. `wish`: what the user wants of it. */
  rewrite: async (id: string, chapter: number, wish: string | null) =>
    rewritten(await invoke<Rewritten | string | null>("review_rewrite", { id, chapter, wish })),
  /** Ends that; `rewrite` then fails with `review_rewrite_stopped`, once the model is done with its sentence. */
  stopRewriting: () => invoke<void>("review_rewrite_stop"),
  /** `print`: with bleed, photos in full and empty pages at the end, for a printer. */
  pdf: (id: string, print: boolean, path: string) => invoke<SavedPdf>("review_pdf", { id, print, path }),
  delete: (id: string) => invoke<void>("review_delete", { id }),
  /** How many go with the open account. */
  ofAccount: () => invoke<number>("reviews_of_account"),
};

/** What a photo folder holds that Base does not read. */
export interface LeftOut {
  videos: number;
  raw: number;
  links: number;
  unreadable: number;
}

/** How far the reading of a folder is. `total` 0: not known yet, or nothing is new. */
export interface FolderReading {
  done: number;
  total: number;
}

export interface PhotoFolder {
  id: string;
  path: string;
  photos: number;
  /** Photos whose file is gone from here and that are nowhere else. */
  missing: number;
  left_out: LeftOut;
  /** When it was last read to the end; `null` also after it was moved. */
  read_at_ms: number | null;
  /** Not connected when it was last read. */
  away: boolean;
  /** Also while it waits for its turn. */
  reading: FolderReading | null;
}

/** A folder is being read, or that is over; `problem`: a code, if a fault ended it early. */
export type FolderTold = ({ folder: string } & FolderReading) | { folder: string; over: true; problem?: string };

/** The photo folders of the open account, or of nobody. Nothing in them is ever changed. */
export const photoFolders = {
  /** In the order they were added. */
  list: () => invoke<PhotoFolder[]>("library_folders"),
  /** How many go with the open account. */
  count: () => invoke<number>("library_folder_count"),
  /** Returns the id of the folder, which is then read in the background. */
  add: (path: string) => invoke<string>("library_folder_add", { path }),
  /** The same folder at another place, where it is read next. */
  move: (folder: string, path: string) => invoke<void>("library_folder_move", { folder, path }),
  /** Forgets the folder and what is known of its photos. */
  remove: (folder: string) => invoke<void>("library_folder_remove", { folder }),
  /** Looks for new photos in the background; `null`: in all folders. */
  read: (folder: string | null) => invoke<void>("library_read", { folder }),
  /** Stops the reading of all folders. */
  stop: () => invoke<void>("library_read_stop"),
  /** The files that could not be read, relative to the folder; at most 500, `left_out.unreadable` counts all. */
  unreadable: (folder: string) => invoke<string[]>("library_unreadable", { folder }),
  /** How many photos `tidy` would forget. */
  tidyCount: () => invoke<number>("library_tidy_count"),
  /** Forgets the missing photos of all folders that are there; returns how many. */
  tidy: () => invoke<number>("library_tidy"),
};

/** What a photo shows, as a model on this computer said once; words of the model, never to be shown as HTML. */
export interface PhotoLabel {
  /** `landscape`, `people`, `lodging`, `building`, `detail` or `other`. */
  shows: string;
  people: number;
  words: string[];
  sentence: string;
}

/** How many photos the run is done with, also those without a good answer. */
export interface LabelProgress {
  done: number;
  total: number;
  /** The model is busy with a book or a text. */
  waiting: boolean;
}

export interface LabelState {
  labelled: number;
  /** Without those that have neither a label nor their file here. */
  all: number;
  missing_files: number;
  running: LabelProgress | null;
  /** A code: why the last run ended early. */
  problem: string | null;
}

export interface FoundPhoto {
  media: string;
  tour: string;
  tour_name: string | null;
  time_ms: number | null;
}

export interface FoundPhotos {
  /** The newest tour first, and by time within it. */
  found: FoundPhoto[];
  /** How many of those looked among have no label yet, but could get one. */
  unlabelled: number;
}

/** Whose photos are labelled: those of these tours, of all tours (`null`), or of all tours and photo folders. */
export type LabelScope = string[] | null | "library";

/** The labels of all photos, of tours and folders; each content counts once. */
export interface LibraryLabelState {
  labelled: number;
  /** Without those that have no label and whose files are not here. */
  all: number;
  /** How many more have no label, as their folders are not connected. */
  away: number;
  running: LabelProgress | null;
  /** A code: why the last run ended early. */
  problem: string | null;
  /** How long a photo takes, about. */
  seconds_each: number;
}

/** What a photo of a tour shows, and the names of who is on it. */
export interface PhotoSays {
  label: PhotoLabel | null;
  people: string[];
}

/** What the photos show, and finding them by it. Only `start` ever asks a model. */
export const photoSearch = {
  /** Resolves once a model is found, else fails with the code of `BookModels.problem`; `photos:labels` tells the rest. */
  start: (scope: LabelScope) =>
    scope === "library"
      ? invoke<void>("photo_labels_start", { tours: null, folders: true })
      : invoke<void>("photo_labels_start", { tours: scope }),
  stop: () => invoke<void>("photo_labels_stop"),
  /** Reads all labels of these tours: not for each event. */
  state: (tours: string[] | null) => invoke<LabelState>("photo_labels_state", { tours }),
  /** Reads all labels too. */
  library: () => invoke<LibraryLabelState>("library_label_state"),
  label: (media: string) => invoke<PhotoSays>("photo_label", { media }),
  /** The words also find the names of who is on a photo. `people` finds all photos somebody is on. Without words and a kind: all that have a label. */
  find: (query: { text: string; shows: string | null }, within: "all" | { tours: string[] } | { photos: string[] }) =>
    invoke<FoundPhotos>("photo_find", { ...query, within }),
};

export type LibrarySource = "all" | "tours" | { folder: string };

export interface LibraryQuery {
  text: string;
  /** The stored name of a kind, `null` for all. */
  shows: string | null;
  source: LibrarySource;
  /** The first and the last year. */
  years: [number, number] | null;
  /** 1 to 12, of any year. */
  month: number | null;
  /** The id of a person who is on it. */
  person: string | null;
}

/** A photo of a tour, or of a photo folder. */
export interface LibraryHit {
  id: string;
  tour: boolean;
}

export interface LibraryFound {
  /** The newest first, those without a date (`null`) at the end; "2026-02". */
  months: { month: string | null; photos: LibraryHit[] }[];
  /** All photos of the source and the period. */
  total: number;
  /** How many of those have no label. */
  unlabelled: number;
  /** The first and the last year there are photos of. */
  years: [number, number] | null;
}

/** What is known of one photo of the library. */
export interface LibraryPhotoInfo {
  /** "2024-05-12"; `null` without a date. */
  day: string | null;
  /** "14:05", only with a day. */
  clock: string | null;
  /** Its tour and the name of that, for a photo of a tour. */
  tour: [string, string | null] | null;
  /** Where the file is, for a photo of a folder. */
  path: string | null;
  /** The file can be read now. */
  here: boolean;
  /** Whether its folder is connected now. */
  folder_here?: boolean;
  label: PhotoLabel | null;
  /** The names of who is on it. */
  people: string[];
}

/** A photo of a photo folder that was taken on a tour. */
export interface FolderPhoto {
  /** As in a `LibraryHit`, not one of the photos of tours. */
  id: string;
  time_ms: number;
  /** Where it was taken, else where the tour was at that time. */
  lat: number | null;
  lon: number | null;
  /** Index of the section of the tour. */
  section: number | null;
}

/** The photos of all tours and photo folders. */
export const library = {
  find: (query: LibraryQuery) => invoke<LibraryFound>("library_find", { query }),
  photo: ({ id, tour }: LibraryHit) => invoke<LibraryPhotoInfo>("library_photo", { id, tour }),
  /** The photos of the folders that were taken on this tour or flight, by time; those it has itself are left out. */
  onTour: (track: string) => invoke<FolderPhoto[]>("library_on_tour", { track }),
  /** Opens the file manager with the file of a photo of a folder marked. */
  showFile: (id: string) => invoke<void>("library_show_file", { id }),
};

/** The search for faces, and the model it needs. */
export interface FacesState {
  model: "missing" | "loading" | "ready" | "broken";
  /** Of the model, while it is loaded: 0 to 1. */
  fraction: number | null;
  on: boolean;
  /** Stopped by the user; it goes on with `start` or the next start of Base. */
  paused: boolean;
  /** Photos; `total` 0: not known yet. */
  running: { done: number; total: number } | null;
  /** How many groups and questions wait for the user. */
  open: number;
  /** A code: why the last run or loading ended early. */
  problem: string | null;
}

/** Looking for faces in the background, with a model on this computer. */
export const faces = {
  state: () => invoke<FacesState>("faces_state"),
  /** Returns at once; `faces:run` tells the rest. */
  loadModel: () => invoke<void>("faces_model_load"),
  cancelModel: () => invoke<void>("faces_model_cancel"),
  /** Turned on, the search begins by itself; turned off, all that is known stays. */
  setOn: (on: boolean) => invoke<void>("faces_set_on", { on }),
  start: () => invoke<void>("faces_start"),
  stop: () => invoke<void>("faces_stop"),
};

export interface Person {
  id: string;
  /** Typed by the user, never to be shown as HTML. */
  name: string;
  /** Those that "Alle Fotos" shows of them. */
  photos: number;
  /** A face to show, if there is one. */
  face: string | null;
}

/** Faces that look like one person. */
export interface FaceGroup {
  size: number;
  faces: string[];
  /** Some of `faces`, as different as possible. */
  examples: string[];
}

/** Whether the face is that person. */
export interface FaceQuestion {
  face: string;
  person: string;
  /** `null`: it is not shown anywhere any more. */
  photo: LibraryHit | null;
}

export interface PeopleOverview {
  persons: Person[];
  /** How many faces do not matter. */
  ignored: number;
  groups: FaceGroup[];
  /** How many more there are. */
  more_groups: number;
  questions: FaceQuestion[];
  more_questions: number;
}

/** A face on a photo in large. */
export interface FaceOnPhoto {
  face: string;
  /** Left, top, width and height in fractions of the upright photo; it may stick out a little. */
  area: [number, number, number, number];
  /** Who it is, or perhaps is; `null`: nobody knows, or it does not matter. */
  person: { id: string; name: string } | null;
  /** `confirmed`: the user said so; `sure`: Base does; `unsure`: the user is to be asked. */
  standing: "confirmed" | "sure" | "unsure" | null;
  /** It does not matter. */
  ignored: boolean;
  /** The user said something of it, which `people.undo` takes back. */
  said: boolean;
}

/** A face on a photo that is looked at to add a person. */
export interface FoundFace {
  index: number;
  area: [number, number, number, number];
  /** The address of a small picture; empty if there is none. */
  picture: string;
}

export interface ChosenFace {
  path: string;
  /** That of the `FoundFace`. */
  index: number;
}

/** Who is who, as the user says it, for the open account or nobody. */
export const people = {
  overview: () => invoke<PeopleOverview>("people_overview"),
  /**
   * Exactly `faces` are this person, who is made if there is none of that name; `others` are somebody else.
   * `insteadOf`: a person the faces are not.
   */
  name: (faces: string[], others: string[], name: string, insteadOf: string | null) =>
    invoke<string>("people_name", { faces, others, name, insteadOf }),
  /** `faces` do not matter; `others` are not among those. */
  ignore: (faces: string[], others: string[]) => invoke<void>("people_ignore", { faces, others }),
  answer: (face: string, person: string, yes: boolean) => invoke<void>("people_answer", { face, person, yes }),
  /** Puts back what was before the last `name`, `ignore`, `answer` or `add`, once; `not_found`: there is nothing to put back. */
  takeBack: () => invoke<void>("people_take_back"),
  /** Takes back all that was said of a face. */
  undo: (face: string) => invoke<void>("people_undo", { face }),
  /** How many persons have a name. */
  count: () => invoke<number>("people_count"),
  /** The faces of a person that came with `add`, from photos that are shown nowhere. */
  added: (person: string) => invoke<string[]>("people_added", { person }),
  /** The faces on a photo, from left to right. */
  onPhoto: ({ id, tour }: LibraryHit) => invoke<FaceOnPhoto[]>("people_on_photo", { id, tour }),
  /** The faces on any photo of this computer, which is only read; takes a second or two. */
  addLook: (path: string) => invoke<FoundFace[]>("people_add_look", { path }),
  /** Nobody adds a person any more: what was found is forgotten, and what is looked at given up. */
  addEnd: () => invoke<void>("people_add_end"),
  /** Keeps the chosen faces of photos that were looked at: they are this person, who is made if there is none of that name. */
  add: (name: string, chosen: ChosenFace[]) => invoke<string>("people_add", { name, chosen }),
  /** Returns the id of the person who has the name now: another one, if both became one. */
  rename: (person: string, name: string) => invoke<string>("people_rename", { person, name }),
  remove: (person: string) => invoke<void>("people_remove", { person }),
  /** Asks again about all faces that did not matter. */
  unignore: () => invoke<void>("people_unignore"),
  /** Forgets all persons and faces, and turns the search off. */
  forgetAll: () => invoke<void>("people_forget_all"),
};

export const events = {
  onFix: (handler: (fix: Fix) => void): Promise<UnlistenFn> =>
    listen<Fix>("location:fix", (e) => handler(e.payload)),
  onRecording: (handler: (status: RecordingStatus) => void): Promise<UnlistenFn> =>
    listen<RecordingStatus>("recording:update", (e) => handler(e.payload)),
  onSourceStatus: (handler: (status: SourceStatus) => void): Promise<UnlistenFn> =>
    listen<SourceStatus>("location:status", (e) => handler(e.payload)),
  onRegionProgress: (handler: (progress: RegionProgress) => void): Promise<UnlistenFn> =>
    listen<RegionProgress>("regions:progress", (e) => handler(e.payload)),
  onBuildProgress: (handler: (progress: StepProgress) => void): Promise<UnlistenFn> =>
    listen<StepProgress>("regions:build", (e) => handler(e.payload)),
  onPublishProgress: (handler: (progress: PublishProgress) => void): Promise<UnlistenFn> =>
    listen<PublishProgress>("publish:progress", (e) => handler(e.payload)),
  /** Once per queued entry: published, failed or cancelled (also while waiting). */
  onPublishDone: (handler: (done: PublishDone) => void): Promise<UnlistenFn> =>
    listen<PublishDone>("publish:done", (e) => handler(e.payload)),
  /** Fraction 0 to 1 of the model download. */
  onWhisperProgress: (handler: (fraction: number) => void): Promise<UnlistenFn> =>
    listen<number>("whisper-progress", (e) => handler(e.payload)),
  onCloseRequest: (handler: (request: number) => void): Promise<UnlistenFn> =>
    listen<number>("app:close-request", (e) => handler(e.payload)),
  /** Every call adds a handler of its own; all of them get every event. */
  onTransfer: (handler: (event: TransferEvent) => void): Promise<UnlistenFn> =>
    listen<TransferEvent>("transfer:event", (e) => handler(e.payload)),
  /** The share was started or failed to start with Base. */
  onShareChanged: (handler: () => void): Promise<UnlistenFn> => listen("share:changed", () => handler()),
  /** The account may have changed: whose entries the page shows now. */
  onAccountChanged: (handler: (overview: AccountOverview) => void): Promise<UnlistenFn> =>
    listen<AccountOverview>("account-changed", (e) => handler(e.payload)),
  onError: (handler: (message: string) => void): Promise<UnlistenFn> =>
    listen<string>("app:error", (e) => handler(e.payload)),
  /** The state of the synchronisation changed. */
  onSyncStatus: (handler: (status: SyncStatus) => void): Promise<UnlistenFn> =>
    listen<SyncStatus>("sync:status", (e) => handler(e.payload)),
  /** A round took these tours from the server: changed, new, deleted, or files arrived. */
  onSyncTours: (handler: (tracks: string[]) => void): Promise<UnlistenFn> =>
    listen<{ tracks: string[] }>("sync:tours", (e) => handler(e.payload.tracks)),
  /** A round took these routes from the server: changed, new, deleted, or their plan arrived. */
  onSyncRoutes: (handler: (routes: string[]) => void): Promise<UnlistenFn> =>
    listen<{ routes: string[] }>("sync:routes", (e) => handler(e.payload.routes)),
  /** A round took gear, packing modules or packing lists from the server: changed, new or deleted. */
  onSyncPack: (handler: () => void): Promise<UnlistenFn> => listen("sync:pack", () => handler()),
  /** The body data changed (here, by the password, or by a round): read them and the open tour again. */
  onBodyChanged: (handler: () => void): Promise<UnlistenFn> => listen("body:changed", () => handler()),
  /** A round took messages or read marks of these chats (chat ids; empty if only the contacts changed). */
  onSyncMessages: (handler: (chats: string[]) => void): Promise<UnlistenFn> =>
    listen<{ chats: string[] }>("sync:messages", (e) => handler(e.payload.chats)),
  /** Somebody is seen or no longer, or their position changed. */
  onLivePositions: (handler: () => void): Promise<UnlistenFn> => listen("live:positions", () => handler()),
  onBooksProgress: (handler: (running: RunningBook) => void): Promise<UnlistenFn> =>
    listen<RunningBook>("books:progress", (e) => handler(e.payload)),
  /** A book began, went on, ended or was deleted. */
  onBooksChanged: (handler: () => void): Promise<UnlistenFn> => listen("books:changed", () => handler()),
  onCalendarsProgress: (handler: (running: RunningCalendar) => void): Promise<UnlistenFn> =>
    listen<RunningCalendar>("calendars:progress", (e) => handler(e.payload)),
  /** A calendar began, went on, ended or was deleted. */
  onCalendarsChanged: (handler: () => void): Promise<UnlistenFn> => listen("calendars:changed", () => handler()),
  onReviewsProgress: (handler: (running: RunningReview) => void): Promise<UnlistenFn> =>
    listen<RunningReview>("reviews:progress", (e) => handler(e.payload)),
  /** A review was put together, or its book began, went on or ended, or it was deleted. */
  onReviewsChanged: (handler: () => void): Promise<UnlistenFn> => listen("reviews:changed", () => handler()),
  /** At most twice a second and before each request to the model, when `waiting` changes, and once when the run is over or stopped, which only the state tells. */
  onPhotoLabels: (handler: (progress: LabelProgress) => void): Promise<UnlistenFn> =>
    listen<LabelProgress>("photos:labels", (e) => handler(e.payload)),
  /** The state of the search for faces: how far it is, that it is over, or that it is known anew who is who. */
  onFacesRun: (handler: (state: FacesState) => void): Promise<UnlistenFn> =>
    listen<FacesState>("faces:run", (e) => handler(e.payload)),
  /** At most twice a second for the folder that is being read, and once when that is over. */
  onFolderReading: (handler: (told: FolderTold) => void): Promise<UnlistenFn> =>
    listen<FolderTold>("library:reading", (e) => handler(e.payload)),
  /** Stored tour values were computed anew or got terrain elevation: the statistics may differ. */
  onStatsChanged: (handler: () => void): Promise<UnlistenFn> => listen("stats:changed", () => handler()),
};

export function isCommandError(e: unknown): e is CommandError {
  return typeof e === "object" && e !== null && "code" in e && "message" in e;
}

/** URL of a photo or voice note (`thumb`: a small JPEG of a photo), served by media.rs. */
export function mediaUrl(id: string, thumb = false): string {
  // Not `convertFileSrc(id + "?thumb")`: that would escape the "?".
  return `${convertFileSrc("", "media")}${id}${thumb ? "?thumb" : ""}`;
}

/** URL of a photo of the library (`thumb`: a small JPEG); those of tours come from `media` as everywhere. */
export function libraryUrl({ id, tour }: LibraryHit, thumb = false): string {
  return tour ? mediaUrl(id, thumb) : `${convertFileSrc("", "library")}${id}${thumb ? "?thumb" : ""}`;
}

/** The small picture of a face. */
export const faceUrl = (face: string): string => `${convertFileSrc("", "library")}${face}?face`;

/** `mediaUrl` for the picture of a message, or a photo or voice note (`PreviewMedia.id`) of a tour in one. */
export function messageMediaUrl(id: string, thumb = false): string {
  return mediaUrl(`message/${id}`, thumb);
}

/** URL of a page or spread of a book, `width` pixels wide; the key changes with what it shows. */
export function bookPartUrl(id: string, part: number, key: string, width: number): string {
  return `${convertFileSrc("", "book")}${id}/part/${part}?k=${encodeURIComponent(key)}&w=${width}`;
}

/** URL of the copy of a photo in a book (`thumb`: a small JPEG). */
export function bookPhotoUrl(id: string, photo: string, thumb = false): string {
  return `${convertFileSrc("", "book")}${id}/photo/${photo}${thumb ? "?thumb" : ""}`;
}

/** URL of a page of a calendar, `width` pixels wide; the key changes with what it shows. */
export function calendarPageUrl(id: string, page: number, key: string, width: number): string {
  return `${convertFileSrc("", "calendar")}${id}/page/${page}?k=${encodeURIComponent(key)}&w=${width}`;
}

/** URL of a page of a review, `width` pixels wide; the key changes with what it shows. */
export function reviewPageUrl(id: string, page: number, key: string, width: number): string {
  return `${convertFileSrc("", "review")}${id}/page/${page}?k=${encodeURIComponent(key)}&w=${width}`;
}

/** URL of the copy of a photo in a review (`thumb`: a small JPEG). */
export function reviewPhotoUrl(id: string, photo: string, thumb = false): string {
  return `${convertFileSrc("", "review")}${id}/photo/${photo}${thumb ? "?thumb" : ""}`;
}

/** URL of the copy of a photo in a calendar (`thumb`: a small JPEG). */
export function calendarPhotoUrl(id: string, photo: string, thumb = false): string {
  return `${convertFileSrc("", "calendar")}${id}/photo/${photo}${thumb ? "?thumb" : ""}`;
}

/** URL of the `picture` of a candidate. */
export const pictureUrl = ({ scheme, path }: CalendarCandidate["picture"]): string => `${convertFileSrc("", scheme)}${path}`;
