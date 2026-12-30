import { ask, btn, busy, byId, call, el, errText, icon, isWorking, listenSteps, safe, tauri } from './ui.js';
import { extra, setStart, whenCounts } from './state.js';
import { draw, find, NAV, nowPage, open, showLive, updateCounts } from './pages.js';
import { startRestore } from './move.js';
import { setLang } from './tr.js';
import { lookForUpdate } from './hw.js';
function caps(full) {
    const w = tauri.window.getCurrentWindow();
    const one = (ic, label, fn) => {
        const b = el('button', `cap ${ic}`, icon(ic, 18));
        b.type = 'button';
        b.setAttribute('aria-label', label);
        b.addEventListener('click', () => void fn());
        return b;
    };
    byId('caps').append(...(full ? [one('min', 'Згорнути', () => w.minimize()), one('max', 'На весь екран', () => w.toggleMaximize())] : []), one('close', 'Закрити', () => w.close()));
}
function nav() {
    const n = byId('nav');
    for (const [key, name, ic] of NAV) {
        if (!key) {
            n.append(el('div', 'nav-head', name));
            continue;
        }
        const b = el('button', '', icon(ic), el('span', 'nav-name', name), el('span', 'nav-info'));
        b.type = 'button';
        b.dataset['key'] = key;
        // У вузькому вікні лишаються самі значки: назву каже підказка
        b.title = name;
        b.setAttribute('aria-label', name);
        // Довга дія показує власну смугу, а сторінку під час неї не міняємо
        b.addEventListener('click', () => !isWorking() && open(key));
        n.append(b);
    }
    n.addEventListener('keydown', (e) => {
        const step = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
        if (!step)
            return;
        e.preventDefault();
        const all = [...n.querySelectorAll('button')];
        all[(all.indexOf(document.activeElement) + step + all.length) % all.length]?.focus();
    });
}
function finder() {
    const f = byId('find');
    f.addEventListener('input', () => {
        const q = f.value.trim();
        if (isWorking())
            return;
        if (q.length >= 2)
            find(q);
        else if (!q && nowPage() === 'find')
            draw('home');
    });
    document.addEventListener('keydown', (e) => {
        if (document.querySelector('dialog[open]'))
            return;
        if (e.ctrlKey && e.code === 'KeyF') {
            e.preventDefault();
            f.focus();
            f.select();
        }
        else if (e.key === 'Escape' && f.value) {
            f.value = '';
            if (nowPage() === 'find')
                draw('home');
        }
        else if (e.key === 'F5' || (e.ctrlKey && e.code === 'KeyR')) {
            e.preventDefault();
            if (!isWorking())
                draw(nowPage());
        }
    });
}
async function tick() {
    // Згорнуте вікно нічого не показує, тож і Windows не питаємо
    if (document.hidden)
        return void setTimeout(() => void tick(), 1000);
    try {
        const n = await call('now');
        showLive(n.live);
        if (n.open && !isWorking() && !document.querySelector('dialog[open]'))
            void safe(() => startRestore('asked'));
    }
    catch {
        // Наступна спроба за дві секунди
    }
    setTimeout(() => void tick(), 2000);
}
async function app() {
    document.body.classList.add('app');
    caps(true);
    nav();
    finder();
    byId('find-icon').append(icon('find'));
    const s = await busy('Дивлюся, як налаштовано Windows', () => call('start'), { delay: 250, stop: false });
    setStart(s);
    byId('foot-os').textContent = s.os;
    byId('foot').textContent = `збірка ${s.build}\nВерсія ${s.version}${s.portable ? ', портативна' : ', by gato'}`;
    whenCounts(updateCounts);
    updateCounts();
    open('home');
    void tick();
    // Не одразу: спершу хай відкриється вікно
    if (s.signed)
        setTimeout(() => void lookForUpdate(false).then((n) => { if (n && nowPage() === 'home' && !isWorking())
            draw('home'); }).catch(() => { }), 3000);
    try {
        const h = await call('hardware');
        extra.skip = new Set(h.skip);
        extra.cpu = h.cpu;
        extra.run = h.run;
        updateCounts();
        if (nowPage() === 'home' && !isWorking())
            draw('home');
    }
    catch {
        // Без цього не відомо лише, що ПК не підходить: поради будуть загальні
    }
}
// ---------- Встановлення й видалення ----------
function setupCheck(text, on) {
    const b = el('input', 'box');
    b.type = 'checkbox';
    b.checked = on;
    return [el('label', 'setup-check', b, el('span', '', text)), b];
}
function setupPage(i) {
    document.body.classList.add('setup');
    caps(false);
    const p = byId('setup');
    p.hidden = false;
    const logo = () => el('div', 'logo big', el('i'), el('i'));
    const say = (title, text, ...acts) => p.replaceChildren(logo(), el('h1', '', title), el('p', 'dim', text), ...acts);
    const quit = () => tauri.window.getCurrentWindow().close();
    if (i.mode === 'remove') {
        const [row, back] = setupCheck('Спершу повернути Windows, як було до WinTweakOptimizer', false);
        say('Видалити WinTweakOptimizer?', 'Ваші налаштування Windows лишаться такими, як зараз. Або програма поверне те, що змінила.', row, btn('Видалити', 'bad', async () => {
            await busy(back.checked ? 'Повертаю налаштування й видаляю' : 'Видаляю', () => call('setup_remove', { revert: back.checked }), { stop: false });
            say('WinTweakOptimizer видалено', back.checked ? 'Налаштування повернуто. Частина подіє після перезавантаження.' : 'Записи про зміни лишилися в ProgramData: якщо встановите програму знову, зможете все повернути.', btn('Закрити', 'main', quit));
        }), btn('Скасувати', 'ghost', quit));
        return;
    }
    const same = i.was === i.version;
    const [d, desk] = setupCheck('Ярлик на робочому столі', i.was ? i.desk : true);
    const [o, run] = setupCheck('Відкрити після встановлення', true);
    const text = i.was ? (same ? 'Ця версія вже встановлена. Можна поставити її заново: налаштування лишаться.' : `Зараз встановлено ${i.was}. Налаштування й записи про зміни лишаться.`) : 'Приватність, швидкодія й лад у Windows 10 і 11. Стане в «Програми», доступна в Пуску.';
    say(`WinTweakOptimizer ${i.version}`, text, d, o, btn(i.was ? (same ? 'Встановити заново' : `Оновити до ${i.version}`) : 'Встановити', 'main', async () => {
        await busy('Встановлюю', () => call('setup_install', { desk: desk.checked }), { stop: false });
        if (run.checked)
            await call('setup_open');
        else
            say('Готово', 'WinTweakOptimizer є в Пуску.', btn('Закрити', 'main', quit));
    }), btn('Зробити портативну версію', 'ghost', async () => {
        const to = await call('setup_portable');
        if (to)
            await ask({ title: 'Портативна версія готова', text: `${to}\n\nСтан і журнал лежатимуть у цій самій теці.`, buttons: ['Добре'] });
    }));
}
async function main() {
    document.addEventListener('contextmenu', (e) => {
        if (!(e.target instanceof HTMLInputElement))
            e.preventDefault();
    });
    document.addEventListener('dragover', (e) => e.preventDefault());
    document.addEventListener('drop', (e) => e.preventDefault());
    await listenSteps();
    const i = await call('setup_info');
    setLang(i.lang);
    if (i.mode === 'app')
        await app();
    else
        setupPage(i);
}
main().catch((e) => void ask({ title: 'WinTweakOptimizer не запустився', text: errText(e), buttons: ['Закрити'] }));
