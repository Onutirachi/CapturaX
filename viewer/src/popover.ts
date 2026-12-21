// The dock's slider popover timing (FR-027), the app's (app/ui/components/slider-button.slint):
// with a mouse, resting 300 ms on the button opens it, and it stays while the pointer is on the
// button or the popover and closes 400 ms after it leaves both; on touch a tap opens it (it stays
// until a tap outside) and holding the button 500 ms toggles its thing (the light, the sound); the
// keyboard focus on the button opens it, and it closes when the focus leaves. No DOM: the clock is
// given, so the rules are tested with a fake one.

export const OPEN_AFTER_MS = 300;
export const CLOSE_AFTER_MS = 400;
export const HOLD_MS = 500;

/** `setTimeout` and `clearTimeout`, or a test's fake. */
export interface Clock {
  set(run: () => void, ms: number): number;
  clear(id: number): void;
}

export class Popover {
  open = false;
  /** Opened by a tap: it stays until a tap outside. */
  private pinned = false;
  private hovered = false;
  private focused = false;
  private opening: number | null = null;
  private closing: number | null = null;
  private holding: number | null = null;
  private held = false;

  constructor(
    private readonly clock: Clock,
    /** The popover opened or closed. */
    private readonly changed: (open: boolean) => void,
    /** A touch hold toggled the thing. */
    private readonly toggle: () => void,
  ) {}

  /** The mouse came onto the button or the popover. */
  enter(): void {
    this.hovered = true;
    this.stop("closing");
    if (!this.open && this.opening === null) {
      this.opening = this.clock.set(() => {
        this.opening = null;
        this.show(true);
      }, OPEN_AFTER_MS);
    }
  }

  /** The mouse left the button or the popover (onto neither). */
  leave(): void {
    this.hovered = false;
    this.stop("opening");
    if (this.open && !this.pinned && !this.focused && this.closing === null) {
      this.closing = this.clock.set(() => {
        this.closing = null;
        this.show(false);
      }, CLOSE_AFTER_MS);
    }
  }

  /** A finger came down on the button. */
  touchDown(): void {
    this.held = false;
    this.stop("holding");
    this.holding = this.clock.set(() => {
      this.holding = null;
      this.held = true;
      this.toggle();
    }, HOLD_MS);
  }

  /** The finger went up: a tap opens it, unless it was a hold. */
  touchUp(): void {
    this.stop("holding");
    if (!this.held) {
      this.pinned = true;
      this.show(true);
    }
    this.held = false;
  }

  /** The finger moved off or the touch was cancelled: neither a tap nor a hold. */
  touchCancel(): void {
    this.stop("holding");
    this.held = false;
  }

  /** A tap or a click outside the button and the popover. */
  outside(): void {
    if (this.pinned) {
      this.close();
    }
  }

  /** The keyboard focus came onto the button. */
  focus(): void {
    this.focused = true;
    this.show(true);
  }

  /** The keyboard focus left the button. */
  blur(): void {
    this.focused = false;
    if (!this.hovered && !this.pinned) {
      this.close();
    }
  }

  /** Opens it now (a right press). */
  openNow(): void {
    this.stop("opening");
    this.stop("closing");
    this.show(true);
  }

  /** Closes it now (the settings open, Esc). */
  close(): void {
    this.stop("opening");
    this.stop("closing");
    this.pinned = false;
    this.show(false);
  }

  private stop(timer: "opening" | "closing" | "holding"): void {
    const id = this[timer];
    if (id !== null) {
      this.clock.clear(id);
      this[timer] = null;
    }
  }

  private show(open: boolean): void {
    if (this.open !== open) {
      this.open = open;
      this.changed(open);
    }
  }
}

/** A slider key's new value: the arrows ±5, Home and End 0 and 100; null for any other key. */
export function keyValue(key: string, value: number): number | null {
  switch (key) {
    case "ArrowUp":
    case "ArrowRight":
      return Math.min(100, value + 5);
    case "ArrowDown":
    case "ArrowLeft":
      return Math.max(0, value - 5);
    case "Home":
      return 0;
    case "End":
      return 100;
    default:
      return null;
  }
}
