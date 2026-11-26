// View preferences: theme, zoom and outline visibility. Applied to the DOM
// here; persisted by Rust (`save_view`).
import type { Theme, ViewSettings } from '../types.ts';

const ZOOM_STEPS = [0.5, 0.67, 0.75, 0.8, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2, 2.5, 3];

export class View {
  private state: ViewSettings = { theme: 'system', zoom: 1, outline: true };

  constructor(
    private readonly doc: HTMLElement,
    private readonly persist: (v: ViewSettings) => void,
  ) {}

  get settings(): ViewSettings {
    return { ...this.state };
  }

  apply(v: ViewSettings, save = false) {
    this.state = { ...v };
    const root = document.documentElement;
    if (v.theme === 'system') delete root.dataset.theme;
    else root.dataset.theme = v.theme;
    // CSS zoom keeps the outline and status bar at their normal size.
    this.doc.style.zoom = String(v.zoom);
    document.body.classList.toggle('vw-no-outline', !v.outline);
    if (save) this.persist(this.settings);
  }

  setTheme(theme: Theme) {
    this.apply({ ...this.state, theme }, true);
  }

  toggleOutline() {
    this.apply({ ...this.state, outline: !this.state.outline }, true);
  }

  zoom(direction: 1 | -1 | 0) {
    let zoom = 1;
    if (direction !== 0) {
      const i = ZOOM_STEPS.findIndex((z) => z >= this.state.zoom - 1e-6);
      const next = direction > 0 ? (ZOOM_STEPS[i] > this.state.zoom + 1e-6 ? i : i + 1) : i - 1;
      zoom = ZOOM_STEPS[Math.max(0, Math.min(ZOOM_STEPS.length - 1, next))];
    }
    this.apply({ ...this.state, zoom }, true);
  }

  /** Menu actions forwarded by Rust (`view` event). */
  handle(action: string) {
    switch (action) {
      case 'outline':
        return this.toggleOutline();
      case 'zoom-in':
        return this.zoom(1);
      case 'zoom-out':
        return this.zoom(-1);
      case 'zoom-reset':
        return this.zoom(0);
      case 'theme-system':
      case 'theme-light':
      case 'theme-dark':
        return this.setTheme(action.slice(6) as Theme);
    }
  }
}
