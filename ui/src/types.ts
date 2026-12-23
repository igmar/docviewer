// Mirrors of the Rust payloads (crates/app/src/{main,document,settings}.rs).

export type Format = 'asciidoc' | 'rst' | 'markdown' | 'pdf';

export interface Diagnostic {
  line: number;
  /** Included file the line refers to; null for the document itself. */
  file: string | null;
  severity: string;
  message: string;
}

export interface LoadedDocument {
  path: string;
  name: string;
  format: Format;
  text: string;
  /** Sanitized HTML for formats converted in Rust (RST, Markdown). */
  html: string | null;
  diagnostics: Diagnostic[];
  load_ms: number;
  /** Directory relative to the document root, URL-encoded, trailing `/`. */
  base: string;
  /** RST: sphinxcontrib-bibtex settings from the project's conf.py. */
  bibtex?: { files: string[]; style: string | null; reference_style: string | null } | null;
}

export interface DocLoaded {
  doc: LoadedDocument;
  fragment: string | null;
  reload: boolean;
}

export type Theme = 'system' | 'light' | 'dark';

export interface ViewSettings {
  theme: Theme;
  zoom: number;
  outline: boolean;
}

export interface UiInit {
  view: ViewSettings;
  smoke: boolean;
  smoke_find: string | null;
  smoke_pdf: string | null;
  /** Diagram kinds with an enabled local renderer. */
  external: string[];
}

export type LinkOutcome =
  | { status: 'opened' }
  | { status: 'external' }
  | { status: 'error'; message: string };

export interface Message {
  severity: string;
  text: string;
  line?: number;
  file?: string | null;
}
