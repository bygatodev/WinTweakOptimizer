// Стан вікна й дії з перемикачами. Сам стан Windows завжди відповідає ядро: вікно нічого не вгадує.
import { ask, busy, byId, call, check, CANCELLED, el, errText, need, row, safe, showBar, toggle, type Check } from './ui.js';

export type St = 'on' | 'off' | 'part' | 'none';
export interface Tweak {
  id: string;
  cat: string;
  grp: string;
  name: string;
  desc: string;
  level: 'safe' | 'care' | 'risk';
  rec: boolean;
  restart: '' | 'explorer' | 'reboot';
  keep: string;
  st: St;
  kits: string[];
}
export interface Tool {
  id: string;
  grp: string;
  name: string;
  desc: string;
  btn: string;
  ask: [string, string, boolean] | null;
  long: boolean;
}
export interface Opts {
  point: boolean;
  dirty: number;
  savedAt: string | null;
  savedTo: string | null;
  dns: boolean;
  /** Змінене поза перемикачами: ключ і назва */
  extra: [string, string][];
  focus: boolean;
  /** Чи питати GitHub раз на день */
  updates: boolean;
  restore: { t: string; n: number } | null;
}
export interface Start {
  version: string;
  portable: boolean;
  /** auto, uk, en */
  lang: string;
  /** Чи вшито ключі, якими перевіряють нову версію */
  signed: boolean;
  moved: string;
  other: boolean;
  note: string;
  dropped: string[];
  os: string;
  build: string;
  win11: boolean;
  tweaks: Tweak[];
  used: Record<string, [string, boolean]>;
  found: string | null;
  returned: { id: string; name: string }[];
  oldmenu: string[];
  unknown: string[];
  cats: [string, string, string][];
  kits: [string, string, string, string][];
  tools: Tool[];
  parts: [string, string, string, boolean][];
  clean: { id: string; grp: string; name: string; desc: string; on: boolean }[];
  catalog: [string, [string, string, string][]][];
  drive: string;
  opts: Opts;
}
export interface After {
  st: Record<string, St>;
  used: Record<string, [string, boolean]>;
  bad: [string, string][];
  opts: Opts;
}
export let S: Start;
export const extra = { skip: new Set<string>(), cpu: '', run: -1, pointDone: false };
export const setStart = (s: Start): void => void (S = s);
export const catName = (id: string): string => S.cats.find((c) => c[0] === id)?.[1] ?? id;

const shown = new Map<string, () => void>();
export const forgetRows = (): void => shown.clear();
let onCounts: () => void = () => {};
export const whenCounts = (fn: () => void): void => void (onCounts = fn);
export const counts = (): void => onCounts();

export function apply(a: After): void {
  for (const t of S.tweaks) {
    const s = a.st[t.id];
    if (s) t.st = s;
  }
  S.used = a.used;
  S.opts = a.opts;
  for (const f of shown.values()) f();
  counts();
}
export const levelTag = (t: Tweak): [string, string] | undefined => (t.level === 'risk' ? ['знижує захист', 'risk'] : t.level === 'care' ? ['має ціну', 'care'] : t.rec ? ['радимо', 'good'] : undefined);
export function tweakRow(t: Tweak): HTMLElement {
  const tip = t.restart === 'reboot' ? 'Подіє після перезавантаження' : t.restart === 'explorer' ? 'Подіє після перезапуску Провідника' : 'Подіє одразу';
  const part = el('span', 'row-info care');
  const sw = toggle(t.name, false, () => switchTweak(t, t.st !== 'on'));
  const show = (): void => {
    sw.setAttribute('aria-checked', String(t.st === 'on'));
    part.textContent = t.st === 'part' ? 'частково' : '';
  };
  show();
  shown.set(t.id, show);
  return row({ name: t.name, desc: t.desc, tag: levelTag(t), tip }, part, sw);
}

export async function switchTweak(t: Tweak, on: boolean): Promise<void> {
  if (on && t.level === 'risk') {
    if ((await ask({ title: `${t.name}?`, text: `${t.desc}\n\nПовернути можна цим самим перемикачем.`, buttons: ['Увімкнути', 'Не треба'], danger: true })).n !== 0) return;
  }
  const a = await busy(on ? 'Вмикаю' : 'Вимикаю', () => call<After>('set_tweaks', { ids: [t.id], on }), { delay: 500, stop: false, sub: t.name });
  apply(a);
  const bad = a.bad[0];
  if (!on && t.keep && !bad) {
    await ask({ title: t.name, text: t.keep, buttons: ['Зрозуміло'] });
    return;
  }
  if (t.restart) need[t.restart] = true;
  if (bad) await ask({ title: on ? 'Увімкнулося не все' : 'Повернулося не все', text: `«${t.name}»\n${bad[1]}`, buttons: ['Зрозуміло'] });
  const tail = t.restart === 'reboot' ? ' Подіє після перезавантаження.' : t.restart === 'explorer' ? ' Подіє після перезапуску Провідника.' : '';
  showBar(`${bad ? 'Не все вдалося' : on ? 'Увімкнено' : 'Вимкнено'}: ${t.name}.${tail}`, () => switchTweak(t, t.st !== 'on'));
}

/** Точка відновлення перед набором змін. true: можна продовжувати */
export async function usePoint(why: string, force = false): Promise<boolean> {
  if (!force && (!S.opts.point || extra.pointDone)) return true;
  let enable = false;
  for (;;) {
    try {
      await busy(enable ? 'Вмикаю захист системи' : 'Створюю точку відновлення', () => call('point', { why: `WinTweakOptimizer: ${why}`, enable }));
      extra.pointDone = true;
      return true;
    } catch (e) {
      const t = errText(e);
      if (t === CANCELLED) return false;
      const go = force ? 'Зрозуміло' : 'Продовжити без точки';
      const b = enable ? [go, 'Скасувати'] : [go, 'Увімкнути захист', 'Скасувати'];
      const r = await ask({ title: enable ? 'Знову не вийшло' : 'Точку відновлення не створено', text: `Найчастіше тому, що захист системи вимкнено.\n${t}\n\nWinTweakOptimizer і без неї памʼятає всі попередні значення.`, buttons: b });
      if (r.n === 1 && !enable) {
        enable = true;
        continue;
      }
      if (r.n === 0 && !force) {
        extra.pointDone = true;
        return true;
      }
      return false;
    }
  }
}
export async function setMany(list: Tweak[], on: boolean, title: string): Promise<void> {
  const a = await busy(title, () => call<After>('set_tweaks', { ids: list.map((t) => t.id), on }));
  apply(a);
  const done = list.filter((t) => t.id in a.st);
  for (const t of done) if (t.restart) need[t.restart] = true;
  await report(a, done.length, list.length);
  const ok = Math.max(0, done.length - a.bad.length);
  showBar(`${on ? 'Увімкнено' : 'Повернуто'}: ${ok}.${done.length < list.length ? ' Решту скасовано.' : ''}${need.reboot ? ' Частина подіє після перезавантаження.' : need.explorer ? ' Частину видно після перезапуску Провідника.' : ''}`);
}
export async function report(a: After, done: number, all: number): Promise<void> {
  if (a.bad.length) {
    await ask({ title: `Готово: ${Math.max(0, done - a.bad.length)} з ${all}`, text: `Решту Windows змінити не дозволила або дозволила частково:\n\n${a.bad.map((b) => (b[0] ? `«${b[0]}»: ${b[1]}` : b[1])).join('\n')}`, buttons: ['Зрозуміло'] });
  }
}
/** Перегляд перед застосуванням: кожен пункт можна зняти */
export async function showPlan(title: string, text: string, list: Tweak[], point = true): Promise<void> {
  const todo = list.filter((t) => t.st !== 'on' && !extra.skip.has(t.id));
  if (!todo.length) {
    await ask({ title, text: 'Тут уже все ввімкнено.', buttons: ['Добре'] });
    return;
  }
  const many = new Set(todo.map((t) => t.cat)).size > 1;
  const rows: [Tweak, Check][] = todo.map((t) => [t, check({ name: t.name, desc: t.desc, tag: t.level === 'safe' ? undefined : levelTag(t), info: many ? catName(t.cat) : '' }, t.level !== 'risk')]);
  if ((await ask({ title, text, buttons: ['Застосувати вибране', 'Скасувати'], rows: rows.map((r) => r[1].row) })).n !== 0) return;
  const pick = rows.filter((r) => r[1].box.checked).map((r) => r[0]);
  if (!pick.length || (point && !(await usePoint(title)))) return;
  await setMany(pick, true, title);
}
/** Що повернула чи скинула Windows, зазвичай після великого оновлення */
export const drift = (): Tweak[] => S.tweaks.filter((t) => S.used[t.id]?.[1] && t.st !== 'on');

export async function runTool(t: Tool, after?: () => unknown): Promise<void> {
  if (t.ask && (await ask({ title: t.ask[0], text: t.ask[1], buttons: [t.btn, 'Скасувати'], danger: t.ask[2] })).n !== 0) return;
  const go = (): Promise<{ bar: string; title: string; text: string; reboot: boolean }> => call('tool_run', { id: t.id });
  const r = await busy(t.name, go, { delay: t.long ? 0 : 500, stop: t.long });
  if (r.reboot) need.reboot = true;
  if (r.title) await ask({ title: r.title, text: r.text, buttons: ['Закрити'] });
  if (r.bar) showBar(r.bar);
  after?.();
}
export const setSub = (t: string): void => void (byId('sub').textContent = t);
export { safe };
