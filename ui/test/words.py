"""Збирає всі українські рядки, які може побачити людина, і показує, чого немає в словнику crates/core/data/en.json.
Запуск: python ui/test/words.py  (код 1, якщо чогось бракує)"""
import json, pathlib, re, sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
CYR = re.compile('[А-Яа-яЄєІіЇїҐґ]')


def ts(s):
    """Рядки з TypeScript; вставки ${…} стають {}, а рядки всередині них беруться окремо"""
    out, i = [], 0

    def skip(i, end):
        depth = 0
        while i < len(s):
            c = s[i]
            if c == end and depth == 0:
                return i + 1
            if s.startswith('//', i):
                i = s.find('\n', i)
                i = len(s) if i < 0 else i
            elif s.startswith('/*', i):
                i = s.index('*/', i) + 2
            elif c in '\'"`':
                i = lit(i)
            elif c == '/' and re.search(r'[(,=:!&|?;]\s*$|return\s*$', s[max(0, i - 12):i]):
                i += 1
                cls = False
                while s[i] != '/' or cls:
                    if s[i] == '\\':
                        i += 1
                    elif s[i] == '[':
                        cls = True
                    elif s[i] == ']':
                        cls = False
                    i += 1
                i += 1
            else:
                depth += c in '{'
                depth -= c in '}'
                i += 1
        return i

    def lit(i):
        q, b = s[i], ''
        i += 1
        while s[i] != q:
            if s[i] == '\\':
                b += {'n': '\n', 't': '\t', 'r': '\r'}.get(s[i + 1], s[i + 1])
                i += 2
            elif q == '`' and s.startswith('${', i):
                b += '{}'
                i = skip(i + 2, '}')
            else:
                b += s[i]
                i += 1
        out.append(b)
        return i + 1

    skip(0, '\0')
    return out


def rust(s):
    s = re.split(r'#\[cfg\(test\)\]\s*mod ', s)[0]
    out = []
    for m in re.finditer(r'//[^\n]*|/\*.*?\*/|r(#*)"(.*?)"\1|"((?:\\.|[^"\\])*)"|\'(?:\\.|[^\'\\])\'', s, re.S):
        if m[3] is not None:
            # Журнал програма пише однією мовою
            before = s[max(0, m.start() - 40):m.start()]
            if re.search(r'write_log\(&?(format!\()?$|expect\($', before):
                continue
            t = re.sub(r'\\\n\s*', '', m[3])
            t = re.sub(r'\\u\{([0-9a-f]+)\}', lambda x: chr(int(x[1], 16)), t)
            t = t.replace('\\n', '\n').replace('\\r', '\r').replace('\\t', '\t').replace('\\"', '"').replace('\\\\', '\\')
            out.append(re.sub(r'\{[^{}]*\}', '{}', t.replace('{{', '\1').replace('}}', '\2')).replace('\1', '{').replace('\2', '}'))
        elif m[2] is not None:
            out.append(m[2])
    return out


def words():
    seen = {}
    for f in sorted((ROOT / 'ui/src').glob('*.ts')):
        if f.name not in ('en.ts', 'tr.ts'):
            for t in ts(f.read_text(encoding='utf-8')):
                seen.setdefault(t, f.name)
    for f in sorted([*(ROOT / 'crates/core/src').glob('*.rs'), *(ROOT / 'app/src').glob('*.rs')]):
        for t in rust(f.read_text(encoding='utf-8')):
            seen.setdefault(t, f.name)
    for f in sorted((ROOT / 'crates/core').rglob('*.ps1')):
        for m in re.finditer(r"'([^'\n]*)'|\"([^\"\n]*)\"", re.sub(r'(?m)^\s*#.*$', '', f.read_text(encoding='utf-8-sig'))):
            seen.setdefault(re.sub(r'\$\([^)]*\)|\$\w+|\{\d\}', '{}', m[1] or m[2] or ''), f.name)
    for t in json.loads((ROOT / 'crates/core/data/tweaks.json').read_text(encoding='utf-8')):
        for k in ('grp', 'name', 'desc', 'keep'):
            seen.setdefault(t.get(k) or '', 'tweaks.json')
    for t in re.findall(r'(?:placeholder|aria-label|title)="([^"]*)"', (ROOT / 'ui/static/index.html').read_text(encoding='utf-8')):
        seen.setdefault(t, 'index.html')
    # Ключі, за якими впізнаємо чужі пункти, людина не бачить: вони малими літерами
    keys = set(re.findall(r'^    \("((?:[^"\\]|\\.)*)", "', (ROOT / 'crates/core/src/verbs.rs').read_text(encoding='utf-8'), re.M))
    keys = {k.replace('\\"', '"') for k in keys}
    return {k: v for k, v in seen.items() if CYR.search(k) and not (k in keys and v == 'verbs.rs')}


if __name__ == '__main__':
    have = json.loads((ROOT / 'crates/core/data/en.json').read_text(encoding='utf-8'))
    skip = set((ROOT / 'ui/test/words-skip.txt').read_text(encoding='utf-8').split('\n')) if (ROOT / 'ui/test/words-skip.txt').exists() else set()
    all_ = words()
    miss = {k: v for k, v in all_.items() if k not in have and k.replace('\n', '\\n') not in skip}
    for k, v in miss.items():
        print(f'{v}\t{json.dumps(k, ensure_ascii=False)}')
    old = [k for k in have if k not in all_]
    print(f'рядків {len(all_)}, без перекладу {len(miss)}, зайвих у словнику {len(old)}', file=sys.stderr)
    sys.exit(bool(miss))
