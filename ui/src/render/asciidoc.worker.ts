import { renderAsciidoc, type AdocOptions } from './asciidoc.ts';

export interface AdocRequest extends AdocOptions {
  id: number;
  text: string;
}

self.onmessage = async (e: MessageEvent<AdocRequest>) => {
  const { id, text, ...opts } = e.data;
  try {
    const result = await renderAsciidoc(text, opts);
    self.postMessage({ id, ok: true, result });
  } catch (err) {
    self.postMessage({ id, ok: false, error: String((err as Error)?.stack ?? err) });
  }
};
