// The page's screens (FR-028, research R7): a pure state machine fed by the server's state (over
// `/api/events`) and by the player. `view` says what each screen shows; main.ts draws it.

/** The states the server sends (contracts/http.md, `/api/events`). */
export type ServerState = "live" | "minimized" | "restarting" | "password" | "ended";

export type Screen =
  | "connecting"
  | "playing"
  | "minimized"
  | "restarting"
  | "full"
  | "password"
  | "ended"
  | "elsewhere"
  | "unsupported";

export type Input =
  /** An `event: state` from `/api/events`. */
  | { kind: "state"; state: ServerState }
  /** The video shows frames. */
  | { kind: "playing" }
  /** The video stopped getting frames (a stalled or ended read, a refetch). */
  | { kind: "stalled" }
  /** The media route answered `403 {"full":true}` (FR-017). */
  | { kind: "full" }
  /** A key was minted after the password screen. */
  | { kind: "unlocked" }
  /** Another tab of this browser took the live (FR-028a). */
  | { kind: "elsewhere" }
  /** **Watch here**: this tab takes it back. */
  | { kind: "here" }
  /** No player works in this browser (FR-024b). */
  | { kind: "unsupported" };

export interface Model {
  readonly server: ServerState | null;
  readonly playing: boolean;
  /** A frame was shown once: the screens over the last frame keep it. */
  readonly frame: boolean;
  readonly full: boolean;
  readonly locked: boolean;
  readonly elsewhere: boolean;
  readonly unsupported: boolean;
}

export const start: Model = {
  server: null,
  playing: false,
  frame: false,
  full: false,
  locked: false,
  elsewhere: false,
  unsupported: false,
};

/** The model after `input`. `ended` and `unsupported` are final, but for another tab taking the live:
    then only **Watch here** goes on, from the start. */
export function step(model: Model, input: Input): Model {
  if (input.kind === "elsewhere") {
    return { ...model, elsewhere: true, playing: false };
  }
  if (model.elsewhere) {
    return input.kind === "here" ? start : model;
  }
  if (screen(model) === "ended" || model.unsupported) {
    return model;
  }
  switch (input.kind) {
    case "state":
      switch (input.state) {
        case "password":
          return { ...model, locked: true, playing: false };
        case "restarting":
          return { ...model, server: "restarting", playing: false };
        default:
          return { ...model, server: input.state };
      }
    case "playing":
      return { ...model, playing: true, frame: true, full: false };
    case "stalled":
      return { ...model, playing: false };
    case "full":
      return { ...model, full: true, playing: false };
    case "unlocked":
      return { ...model, locked: false };
    case "unsupported":
      return { ...model, unsupported: true, playing: false };
    case "here":
      return model;
  }
}

/** The screen a model shows, the first that applies. */
export function screen(model: Model): Screen {
  if (model.elsewhere) {
    return "elsewhere";
  }
  if (model.server === "ended") {
    return "ended";
  }
  if (model.unsupported) {
    return "unsupported";
  }
  if (model.locked) {
    return "password";
  }
  if (model.full) {
    return "full";
  }
  if (model.server === "restarting") {
    return "restarting";
  }
  if (model.server === "minimized") {
    return "minimized";
  }
  if (model.playing && model.server === "live") {
    return "playing";
  }
  return "connecting";
}

export interface View {
  /** The message's text key (lang/*.json), none on screens without words. */
  readonly message: string | null;
  readonly spinner: boolean;
  /** The video: the live, its last frame under the screen, or hidden. */
  readonly video: "live" | "last" | "hidden";
  /** The password form (US3 fills it). */
  readonly password: boolean;
  /** "Open in another tab" with **Watch here**. */
  readonly elsewhere: boolean;
}

/** Whether the video's own fullscreen (the iPhone's, which has no element fullscreen) must end: it
    shows the video alone, so a screen that hides the video ("Live ended", the password...) would be
    a frozen frame there; over the last frame (minimized, restarting) it stays (FR-027). */
export function leavesVideoFullscreen(shown: View): boolean {
  return shown.video === "hidden";
}

/** What `screen` shows; `frame` is whether a frame was ever shown. */
export function view(screen: Screen, frame: boolean): View {
  const last = frame ? "last" : "hidden";
  switch (screen) {
    case "connecting":
      return { message: null, spinner: true, video: last, password: false, elsewhere: false };
    case "playing":
      return { message: null, spinner: false, video: "live", password: false, elsewhere: false };
    case "minimized":
      return { message: "minimized", spinner: false, video: last, password: false, elsewhere: false };
    case "restarting":
      return { message: null, spinner: true, video: last, password: false, elsewhere: false };
    case "full":
      return { message: "full", spinner: false, video: "hidden", password: false, elsewhere: false };
    case "password":
      return { message: null, spinner: false, video: "hidden", password: true, elsewhere: false };
    case "ended":
      return { message: "ended", spinner: false, video: "hidden", password: false, elsewhere: false };
    case "elsewhere":
      return { message: null, spinner: false, video: "hidden", password: false, elsewhere: true };
    case "unsupported":
      return { message: "unsupported", spinner: false, video: "hidden", password: false, elsewhere: false };
  }
}
