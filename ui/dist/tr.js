// Переклад вікна. Код і ядро пишуть українською, словник data/en.json один на вікно й ядро.
// Перекладає спостерігач за сторінкою: жоден підпис не мине його, хоч би звідки прийшов. Чуже (назви програм, шляхи) позначено translate="no".
import { D } from './en.js';
const CYR = /[А-Яа-яЄєІіЇїҐґ]/;
let on = false;
export const lang = () => (on ? 'en' : 'uk');
const UNITS = {
    Б: 'B', КБ: 'KB', МБ: 'MB', ГБ: 'GB', ТБ: 'TB', 'Б/с': 'B/s', 'КБ/с': 'KB/s', 'МБ/с': 'MB/s', 'ГБ/с': 'GB/s', 'Мбіт/с': 'Mbps', 'Гбіт/с': 'Gbps', 'МТ/с': 'MT/s',
    Вт: 'W', 'Вт·год': 'Wh', В: 'V', МГц: 'MHz', ГГц: 'GHz', Гц: 'Hz', мс: 'ms', с: 's', хв: 'min', год: 'h', діб: 'd', 'міс.': 'mo', 'р.': 'y', мм: 'mm', см: 'cm', 'об/хв': 'rpm', біт: 'bit', біти: 'bit', нм: 'nm',
};
const UNIT = new RegExp(`(\\d+)(?:,(\\d+))?([ \\u00a0]?)(${Object.keys(UNITS).sort((a, b) => b.length - a.length).map((u) => u.replace(/[.·/]/g, '\\$&')).join('|')})(?![А-Яа-яЄєІіЇїҐґʼ])`, 'g');
const units = (s) => s.replace(UNIT, (_, a, b, sp, u) => `${a}${b ? `.${b}` : ''}${sp}${UNITS[u]}`).replace(/(\d{4}) о (\d\d:)/g, '$1, $2');
const TPL = Object.entries(D)
    .filter(([k]) => k.includes('{}'))
    .sort((a, b) => b[0].length - a[0].length)
    .map(([k, v]) => ({ short: k.replace(/\{\}|[^А-Яа-яЄєІіЇїҐґʼ]/g, '').length < 9, re: new RegExp(`^${k.split('{}').map((p) => p.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('([\\s\\S]*?)')}$`), v }));
const LOW = Object.fromEntries(Object.entries(D).map(([k, v]) => [k.toLowerCase(), v.toLowerCase()]));
const exact = (s) => D[s] ?? near(s) ?? LOW[s];
const near = (s) => (D[`${s}.`]?.replace(/\.$/, '')) ?? (s.endsWith('.') ? D[s.slice(0, -1)] && `${D[s.slice(0, -1)]}.` : undefined);
const SEPS = ['\n', ' · ', '; ', '. ', ': ', ', ', '  '];
/** Коротким взірцям на кшталт «{} з {}» віримо лише тоді, коли речення вже не ділиться */
function fit(s, short) {
    for (const t of TPL) {
        const m = t.short === short ? t.re.exec(s) : null;
        // {} по черзі, {2} за номером: порядок слів у мовах різний
        if (m) {
            let i = 0;
            const r = t.v.replace(/\{(\d?)\}/g, (_, n) => go(m[n ? Number(n) : ++i] ?? ''));
            if (!short || !CYR.test(r))
                return r;
        }
    }
    return undefined;
}
const seen = new Map();
function go(s) {
    if (!CYR.test(s))
        return /^\d+,\d+$/.test(s) ? s.replace(',', '.') : s;
    const whole = exact(s);
    if (whole !== undefined)
        return whole;
    const u = units(s);
    if (!CYR.test(u))
        return u;
    const long = fit(s, false);
    if (long !== undefined)
        return long;
    const t = s.trim();
    if (t !== s)
        return s.replace(t, () => go(t));
    for (const sep of SEPS) {
        if (!s.includes(sep))
            continue;
        const parts = s.split(sep);
        const done = parts.map(go);
        if (done.some((p, i) => p !== parts[i]))
            return done.join(sep);
    }
    const q = s.replace(/«([^«»]*)»/g, (_, x) => `“${go(x)}”`);
    return fit(s, true) ?? (q !== s ? q : u);
}
export function tr(s) {
    if (!on || !s)
        return s;
    let r = seen.get(s);
    if (r === undefined) {
        r = go(s);
        if (seen.size > 5000)
            seen.clear();
        seen.set(s, r);
    }
    return r;
}
const ATTRS = ['title', 'aria-label', 'placeholder'];
const own = (e) => !!e?.closest('[translate=no]');
function text(n) {
    if (!CYR.test(n.data) || own(n.parentElement))
        return;
    const t = tr(n.data);
    if (t !== n.data)
        n.data = t;
}
function attrs(e) {
    for (const a of ATTRS) {
        const v = e.getAttribute(a);
        if (!v || !CYR.test(v) || own(e))
            continue;
        const t = tr(v);
        if (t !== v)
            e.setAttribute(a, t);
    }
}
function tree(n) {
    if (n instanceof Text)
        return text(n);
    if (!(n instanceof Element))
        return;
    attrs(n);
    const w = document.createTreeWalker(n, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT);
    while (w.nextNode()) {
        if (w.currentNode instanceof Text)
            text(w.currentNode);
        else
            attrs(w.currentNode);
    }
}
export function setLang(l) {
    on = l === 'en';
    document.documentElement.lang = lang();
    if (!on)
        return;
    tree(document.body);
    new MutationObserver((list) => {
        for (const m of list) {
            if (m.type === 'childList')
                m.addedNodes.forEach(tree);
            else if (m.type === 'attributes')
                attrs(m.target);
            else
                text(m.target);
        }
    }).observe(document.body, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ATTRS });
}
