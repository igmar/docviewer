declare module 'wavedrom' {
  const wavedrom: {
    waveSkin: Record<string, unknown>;
    renderAny(index: number, source: unknown, skins: Record<string, unknown>): unknown;
    onml: { stringify(tree: unknown): string };
  };
  export default wavedrom;
}
declare module 'wavedrom/skins/*' {
  const skin: Record<string, unknown>;
  export default skin;
}
declare module 'bytefield-svg' {
  export default function generate(source: string, options?: Record<string, unknown>): string;
}
