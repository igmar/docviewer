// GitHub Octicons (MIT) for sphinx-design's `:octicon:` role and dropdown
// icons: `<span class="vw-octicon" data-name data-size>` gets the SVG. The
// icon data (~1 MB) is a separate chunk, loaded only when a page uses one.

interface Octicon {
  heights: Record<string, { width: number; path: string }>;
}

export async function fillOcticons(doc: HTMLElement): Promise<number> {
  const spans = Array.from(doc.querySelectorAll<HTMLElement>('span.vw-octicon[data-name]'));
  if (spans.length === 0) return 0;
  const data = (await import('@primer/octicons/build/data.json')).default as unknown as Record<string, Octicon>;
  let missing = 0;
  for (const span of spans) {
    const icon = data[span.dataset.name ?? ''];
    if (!icon) {
      missing++;
      span.textContent = `:${span.dataset.name}:`;
      span.classList.add('vw-octicon-missing');
      continue;
    }
    const size = (span.dataset.size ?? '16').trim();
    const px = Number.parseFloat(size);
    // The larger drawing for big icons, as sphinx-design does.
    const variant = /^\d+(px)?$/.test(size) && px >= 24 && icon.heights['24'] ? '24' : Object.keys(icon.heights)[0];
    const { width, path } = icon.heights[variant];
    const h = Number(variant);
    const dim = /^\d+$/.test(size) ? `${size}px` : size;
    span.innerHTML = `<svg viewBox="0 0 ${width} ${h}" style="height:${dim};width:auto" fill="currentColor" aria-hidden="true">${path}</svg>`;
  }
  return missing;
}
