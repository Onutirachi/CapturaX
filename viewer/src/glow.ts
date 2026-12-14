// The ambient light's math (FR-027; preview extras FR-002), the app's (app/src/render/glow.rs and
// composite.wgsl's `glow`): a 32 × 18 field of the video eased over time, blurred, then drawn
// larger with a cubic B-spline, saturated and lifted. Pure: the page feeds it the frames' pixels.
// The fields hold RGB in 0–1, three numbers a texel, row by row.

export const FIELD_WIDTH = 32;
export const FIELD_HEIGHT = 18;
/** The easing's time constant. */
export const TAU_MS = 150;
/** The longest time step the easing takes; a longer pause fills the history instead. */
export const MAX_STEP_MS = 100;
/** The shortest time between two updates (every frame at 60 fps, every other one at 120). */
export const UPDATE_MS = 15;
/** The Gaussian blur's deviation on the field, in texels. */
export const BLUR_SIGMA = 2;
export const SATURATION = 1.5;
/** Each channel to this power after the saturation: dark colours brighten a lot, bright ones little. */
export const LIFT = 0.5;
/** The light's opacity at full intensity. */
export const ALPHA = 0.9;
/** How much the light reaches past each side of the stage. */
export const EDGE_GROW = 0.05;

const WEIGHTS = [0.2126, 0.7152, 0.0722];

/** How much of the new field one update blends in: `1 − exp(−dt / τ)`, `dt` at most 100 ms. */
export function easeFactor(dtMs: number): number {
  const dt = Math.min(Math.max(dtMs, 0), MAX_STEP_MS);
  return 1 - Math.exp(-dt / TAU_MS);
}

/** What an update does now: wait (too soon), fill (first, or after a pause) or ease by a factor. */
export type Due = { kind: "wait" } | { kind: "fill" } | { kind: "ease"; factor: number };

export function due(lastMs: number | null, nowMs: number): Due {
  if (lastMs === null) {
    return { kind: "fill" };
  }
  const dt = nowMs - lastMs;
  if (dt > MAX_STEP_MS || dt < 0) {
    return { kind: "fill" };
  }
  if (dt < UPDATE_MS) {
    return { kind: "wait" };
  }
  return { kind: "ease", factor: easeFactor(dt) };
}

/** A field from RGBA bytes (a canvas's pixels). */
export function fieldFrom(rgba: ArrayLike<number>): Float32Array {
  const texels = Math.floor(rgba.length / 4);
  const field = new Float32Array(texels * 3);
  for (let i = 0; i < texels; i++) {
    field[i * 3] = rgba[i * 4] / 255;
    field[i * 3 + 1] = rgba[i * 4 + 1] / 255;
    field[i * 3 + 2] = rgba[i * 4 + 2] / 255;
  }
  return field;
}

/** Moves `history` towards `field` by `factor`, in place. */
export function ease(history: Float32Array, field: Float32Array, factor: number): void {
  for (let i = 0; i < history.length; i++) {
    history[i] += (field[i] - history[i]) * factor;
  }
}

/** The separable Gaussian blur of `field`, the edges clamped (the radius is 3 deviations). */
export function blur(field: Float32Array, width: number, height: number, sigma: number = BLUR_SIGMA): Float32Array {
  const radius = Math.min(Math.ceil(sigma * 3), 16);
  const kernel: number[] = [];
  let total = 0;
  for (let i = -radius; i <= radius; i++) {
    const w = Math.exp(-(i * i) / (2 * sigma * sigma));
    kernel.push(w);
    total += w;
  }
  const pass = (from: Float32Array, dx: number, dy: number): Float32Array => {
    const to = new Float32Array(from.length);
    for (let y = 0; y < height; y++) {
      for (let x = 0; x < width; x++) {
        for (let c = 0; c < 3; c++) {
          let sum = 0;
          for (let i = -radius; i <= radius; i++) {
            const sx = Math.min(Math.max(x + dx * i, 0), width - 1);
            const sy = Math.min(Math.max(y + dy * i, 0), height - 1);
            sum += kernel[i + radius] * from[(sy * width + sx) * 3 + c];
          }
          to[(y * width + x) * 3 + c] = sum / total;
        }
      }
    }
    return to;
  };
  return pass(pass(field, 1, 0), 0, 1);
}

/** The colour shown for an RGB in 0–1: saturated around its grey, clamped, then lifted. */
export function shade(r: number, g: number, b: number): [number, number, number] {
  const l = r * WEIGHTS[0] + g * WEIGHTS[1] + b * WEIGHTS[2];
  const one = (c: number): number => Math.pow(Math.min(Math.max(l + SATURATION * (c - l), 0), 1), LIFT);
  return [one(r), one(g), one(b)];
}

/** The cubic B-spline's weights for the texels at base − 1, base, base + 1 and base + 2. */
function spline(f: number): [number, number, number, number] {
  const f2 = f * f;
  const f3 = f2 * f;
  return [(1 - 3 * f + 3 * f2 - f3) / 6, (4 - 6 * f2 + 3 * f3) / 6, (1 + 3 * f + 3 * f2 - 3 * f3) / 6, f3 / 6];
}

/**
 * Draws the blurred `field` at `outWidth` × `outHeight` into `out` (RGBA bytes, opaque): the cubic
 * B-spline between the texels (no bilinear diamonds), then [`shade`].
 */
export function draw(
  field: Float32Array,
  width: number,
  height: number,
  outWidth: number,
  outHeight: number,
  out: Uint8ClampedArray,
): void {
  const at = (x: number, y: number, c: number): number =>
    field[(Math.min(Math.max(y, 0), height - 1) * width + Math.min(Math.max(x, 0), width - 1)) * 3 + c];
  const rgb = [0, 0, 0];
  for (let oy = 0; oy < outHeight; oy++) {
    const py = ((oy + 0.5) / outHeight) * height - 0.5;
    const by = Math.floor(py);
    const wy = spline(py - by);
    for (let ox = 0; ox < outWidth; ox++) {
      const px = ((ox + 0.5) / outWidth) * width - 0.5;
      const bx = Math.floor(px);
      const wx = spline(px - bx);
      for (let c = 0; c < 3; c++) {
        let sum = 0;
        for (let j = 0; j < 4; j++) {
          let row = 0;
          for (let i = 0; i < 4; i++) {
            row += wx[i] * at(bx - 1 + i, by - 1 + j, c);
          }
          sum += wy[j] * row;
        }
        rgb[c] = sum;
      }
      const [r, g, b] = shade(rgb[0], rgb[1], rgb[2]);
      const o = (oy * outWidth + ox) * 4;
      out[o] = Math.round(r * 255);
      out[o + 1] = Math.round(g * 255);
      out[o + 2] = Math.round(b * 255);
      out[o + 3] = 255;
    }
  }
}
