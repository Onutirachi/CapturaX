// The app's look around the video (FR-026, research R7): what `/api/status` gives, read safely,
// and the video's box inside the stage. Pure.

export type Background = "theme" | "black";
export type Shadow = "always" | "ambient" | "off";

export interface Look {
  readonly background: Background;
  readonly watermark: boolean;
  readonly shadow: Shadow;
}

/** The app's defaults (F56, F57, F58), for a status that cannot be read. */
export const defaultLook: Look = { background: "theme", watermark: true, shadow: "always" };

/** The look in a `/api/status` body; each value not understood is its default. */
export function readLook(status: unknown): Look {
  const look = (status as { look?: Record<string, unknown> } | null)?.look;
  if (look === undefined || look === null || typeof look !== "object") {
    return defaultLook;
  }
  const background = look.background === "black" ? "black" : "theme";
  const watermark = typeof look.watermark === "boolean" ? look.watermark : defaultLook.watermark;
  const shadow = look.shadow === "ambient" || look.shadow === "off" ? look.shadow : "always";
  return { background, watermark, shadow };
}

/** The video's box: its picture fitted whole in the stage, centered (`object-fit: contain`). */
export function fitBox(
  stageWidth: number,
  stageHeight: number,
  videoWidth: number,
  videoHeight: number,
): { width: number; height: number } {
  if (videoWidth <= 0 || videoHeight <= 0 || stageWidth <= 0 || stageHeight <= 0) {
    return { width: stageWidth, height: stageHeight };
  }
  const scale = Math.min(stageWidth / videoWidth, stageHeight / videoHeight);
  return { width: Math.round(videoWidth * scale), height: Math.round(videoHeight * scale) };
}
