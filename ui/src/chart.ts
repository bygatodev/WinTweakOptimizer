// Маленькі графіки: SVG без бібліотек. Лінія завжди вміщується, товщина не розтягується.
import { el } from './ui.js';

const NS = 'http://www.w3.org/2000/svg';
export interface Line {
  /** Колір із палітри: blue, green, gold */
  tint: string;
  data: (number | null)[];
}
function path(d: string, cls: string): SVGPathElement {
  const p = document.createElementNS(NS, 'path');
  p.setAttribute('d', d);
  p.setAttribute('class', cls);
  p.setAttribute('vector-effect', 'non-scaling-stroke');
  return p;
}
/** `max`: верх шкали. `n`: скільки точок на всю ширину, щоб графік ріс справа наліво */
export function chart(label: string, lines: Line[], o: { max?: number; n?: number; cls?: string } = {}): SVGSVGElement {
  const s = document.createElementNS(NS, 'svg');
  s.setAttribute('viewBox', '0 0 100 40');
  s.setAttribute('preserveAspectRatio', 'none');
  s.setAttribute('class', `chart ${o.cls ?? ''}`);
  s.setAttribute('role', 'img');
  s.setAttribute('aria-label', label);
  const top = Math.max(o.max ?? 0, ...(o.max ? [] : lines.flatMap((l) => l.data.map((v) => v ?? 0))), 1e-9);
  s.append(path('M0,39.5 H100', 'axis'), path('M0,20 H100', 'axis dash'));
  for (const l of lines) {
    const n = Math.max(o.n ?? l.data.length, 2);
    const from = n - l.data.length;
    let d = '';
    let first = -1;
    let last = 0;
    l.data.forEach((v, i) => {
      if (v === null) return;
      const x = ((from + i) / (n - 1)) * 100;
      const y = 39 - Math.min(Math.max(v / top, 0), 1) * 37;
      d += `${first < 0 ? 'M' : 'L'}${x.toFixed(2)},${y.toFixed(2)} `;
      if (first < 0) first = x;
      last = x;
    });
    if (first < 0) continue;
    if (lines.length === 1) s.append(path(`${d}L${last.toFixed(2)},40 L${first.toFixed(2)},40 Z`, `area ${l.tint}`));
    s.append(path(d, `line ${l.tint}`));
  }
  return s;
}
/** Кільце з числом усередині: оцінка від 0 до 100 */
export function ring(value: number | null, tint: string, label: string): HTMLElement {
  const s = document.createElementNS(NS, 'svg');
  s.setAttribute('viewBox', '0 0 80 80');
  s.setAttribute('aria-hidden', 'true');
  const c = (cls: string, part: number): SVGCircleElement => {
    const e = document.createElementNS(NS, 'circle');
    for (const [k, v] of [['cx', '40'], ['cy', '40'], ['r', '34'], ['class', cls], ['pathLength', '100'], ['stroke-dasharray', `${part} 100`], ['transform', 'rotate(-90 40 40)']] as const) e.setAttribute(k, v);
    return e;
  };
  s.append(c('back', 100));
  if (value) s.append(c(`fore ${tint}`, value));
  const e = el('div', 'ring', s, el('strong', '', value === null ? '?' : `${value}%`));
  e.setAttribute('role', 'img');
  e.setAttribute('aria-label', label);
  return e;
}
export const legend = (tint: string, text: string): HTMLElement => el('span', `legend ${tint}`, text);
