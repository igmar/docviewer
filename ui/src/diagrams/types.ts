export interface RenderedDiagram {
  /** The diagram as SVG (shown as an image). */
  svg?: string;
  /** Or an interactive element shown as is (STL models). */
  element?: HTMLElement;
  /** Drawn for a dark background (e.g. WaveDrom's `dark` skin). */
  dark?: boolean;
}
