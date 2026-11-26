import { renderAsciidoc } from './asciidoc.ts';

export interface AdocRequest {
  id: number;
  text: string;
  name: string;
}

self.onmessage = async (e: MessageEvent<AdocRequest>) => {
  const { id, text, name } = e.data;
  try {
    const result = await renderAsciidoc(text, name);
    self.postMessage({ id, ok: true, result });
  } catch (err) {
    self.postMessage({ id, ok: false, error: String((err as Error)?.stack ?? err) });
  }
};
