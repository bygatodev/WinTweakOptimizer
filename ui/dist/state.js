// Стан вікна й дії з перемикачами. Сам стан Windows завжди відповідає ядро: вікно нічого не вгадує.
import { ask, busy, byId, call, check, CANCELLED, el, errText, need, row, safe, showBar, toggle } from './ui.js';
export let S;
export const extra = { skip: new Set(), cpu: '', run: -1, pointDone: false };
export const setStart = (s) => void (S = s);
export const catName = (id) => S.cats.find((c) => c[0] === id)?.[1] ?? id;
const shown = new Map();
export const forgetRows = () => shown.clear();
let onCounts = () => { };
export const whenCounts = (fn) => void (onCounts = fn);
export const counts = () => onCounts();
export function apply(a) {
    for (const t of S.tweaks) {
        const s = a.st[t.id];
        if (s)
            t.st = s;
    }
    S.used = a.used;
    S.opts = a.opts;
    for (const f of shown.values())
        f();
    counts();
}
export const levelTag = (t) => (t.level === 'risk' ? ['знижує захист', 'risk'] : t.level === 'care' ? ['має ціну', 'care'] : t.rec ? ['радимо', 'good'] : undefined);
export function tweakRow(t) {
    const tip = t.restart === 'reboot' ? 'Подіє після перезавантаження' : t.restart === 'explorer' ? 'Подіє після перезапуску Провідника' : 'Подіє одразу';
    const part = el('span', 'row-info care');
    const sw = toggle(t.name, false, () => switchTweak(t, t.st !== 'on'));
    const show = () => {
        sw.setAttribute('aria-checked', String(t.st === 'on'));
        part.textContent = t.st === 'part' ? 'частково' : '';
    };
    show();
    shown.set(t.id, show);
    return row({ name: t.name, desc: t.desc, tag: levelTag(t), tip }, part, sw);
}
export async function switchTweak(t, on) {
    if (on && t.level === 'risk') {
        if ((await ask({ title: `${t.name}?`, text: `${t.desc}\n\nПовернути можна цим самим перемикачем.`, buttons: ['Увімкнути', 'Не треба'], danger: true })).n !== 0)
            return;
    }
    const a = await busy(on ? 'Вмикаю' : 'Вимикаю', () => call('set_tweaks', { ids: [t.id], on }), { delay: 500, stop: false, sub: t.name });
    apply(a);
    const bad = a.bad[0];
    if (!on && t.keep && !bad) {
        await ask({ title: t.name, text: t.keep, buttons: ['Зрозуміло'] });
        return;
    }
    if (t.restart)
        need[t.restart] = true;
    if (bad)
        await ask({ title: on ? 'Увімкнулося не все' : 'Повернулося не все', text: `«${t.name}»\n${bad[1]}`, buttons: ['Зрозуміло'] });
    const tail = t.restart === 'reboot' ? ' Подіє після перезавантаження.' : t.restart === 'explorer' ? ' Подіє після перезапуску Провідника.' : '';
    showBar(`${bad ? 'Не все вдалося' : on ? 'Увімкнено' : 'Вимкнено'}: ${t.name}.${tail}`, () => switchTweak(t, t.st !== 'on'));
}
/** Точка відновлення перед набором змін. true: можна продовжувати */
export async function usePoint(why, force = false) {
    if (!force && (!S.opts.point || extra.pointDone))
        return true;
    let enable = false;
    for (;;) {
        try {
            await busy(enable ? 'Вмикаю захист системи' : 'Створюю точку відновлення', () => call('point', { why: `WinTweakOptimizer: ${why}`, enable }));
            extra.pointDone = true;
            return true;
        }
        catch (e) {
            const t = errText(e);
            if (t === CANCELLED)
                return false;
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
export async function setMany(list, on, title) {
    const a = await busy(title, () => call('set_tweaks', { ids: list.map((t) => t.id), on }));
    apply(a);
    const done = list.filter((t) => t.id in a.st);
    for (const t of done)
        if (t.restart)
            need[t.restart] = true;
    await report(a, done.length, list.length);
    const ok = Math.max(0, done.length - a.bad.length);
    showBar(`${on ? 'Увімкнено' : 'Повернуто'}: ${ok}.${done.length < list.length ? ' Решту скасовано.' : ''}${need.reboot ? ' Частина подіє після перезавантаження.' : need.explorer ? ' Частину видно після перезапуску Провідника.' : ''}`);
}
export async function report(a, done, all) {
    if (a.bad.length) {
        await ask({ title: `Готово: ${Math.max(0, done - a.bad.length)} з ${all}`, text: `Решту Windows змінити не дозволила або дозволила частково:\n\n${a.bad.map((b) => (b[0] ? `«${b[0]}»: ${b[1]}` : b[1])).join('\n')}`, buttons: ['Зрозуміло'] });
    }
}
/** Перегляд перед застосуванням: кожен пункт можна зняти */
export async function showPlan(title, text, list, point = true) {
    const todo = list.filter((t) => t.st !== 'on' && !extra.skip.has(t.id));
    if (!todo.length) {
        await ask({ title, text: 'Тут уже все ввімкнено.', buttons: ['Добре'] });
        return;
    }
    const many = new Set(todo.map((t) => t.cat)).size > 1;
    const rows = todo.map((t) => [t, check({ name: t.name, desc: t.desc, tag: t.level === 'safe' ? undefined : levelTag(t), info: many ? catName(t.cat) : '' }, t.level !== 'risk')]);
    if ((await ask({ title, text, buttons: ['Застосувати вибране', 'Скасувати'], rows: rows.map((r) => r[1].row) })).n !== 0)
        return;
    const pick = rows.filter((r) => r[1].box.checked).map((r) => r[0]);
    if (!pick.length || (point && !(await usePoint(title))))
        return;
    await setMany(pick, true, title);
}
/** Що повернула чи скинула Windows, зазвичай після великого оновлення */
export const drift = () => S.tweaks.filter((t) => S.used[t.id]?.[1] && t.st !== 'on');
export async function runTool(t, after) {
    if (t.ask && (await ask({ title: t.ask[0], text: t.ask[1], buttons: [t.btn, 'Скасувати'], danger: t.ask[2] })).n !== 0)
        return;
    const go = () => call('tool_run', { id: t.id });
    const r = await busy(t.name, go, { delay: t.long ? 0 : 500, stop: t.long });
    if (r.reboot)
        need.reboot = true;
    if (r.title)
        await ask({ title: r.title, text: r.text, buttons: ['Закрити'] });
    if (r.bar)
        showBar(r.bar);
    after?.();
}
export const setSub = (t) => void (byId('sub').textContent = t);
export { safe };
