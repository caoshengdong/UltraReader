#!/usr/bin/env python3
"""The interface's text and its translations.

The interface is written in Simplified Chinese; its text is the key of every table in
nsh-app/src/locales/<code>.json.

  tools/locales.py list            the text to translate, as a JSON array
  tools/locales.py check           every table has every text, no other, and the same {0} {1}…;
                                   a word may follow a number's singular and plural: {0:day|days}
  tools/locales.py prune           drops text the interface no longer has from every table
  tools/locales.py index           writes locales/index.ts after a table was added
"""
import glob, json, os, re, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LOCALES = os.path.join(ROOT, "nsh-app/src/locales")
HAN = re.compile(r"[\u4e00-\u9fff]")
LITERAL = r'"((?:[^"\\]|\\.)*)"'


def unescape(text):
    return json.loads('"%s"' % text)


def source():
    found = []
    def add(text):
        if text not in found:
            found.append(text)
    # What the interface passes to t() and marks with tr().
    for path in sorted(glob.glob(os.path.join(ROOT, "nsh-app/src/*.ts*")) + [os.path.join(ROOT, "nsh-app", name) for name in ("App.tsx", "Phone.tsx")]):
        if "test" in os.path.basename(path):
            continue
        for match in re.finditer(r"\bt(?:r|n)?\(" + LITERAL, open(path, encoding="utf-8").read()):
            add(unescape(match.group(1)))
    # What the native side tells the reader: its messages go through tn().
    native = glob.glob(os.path.join(ROOT, "src/*.cpp")) + glob.glob(os.path.join(ROOT, "nsh-app/ext/ultra-reader-native/src/*.rs")) + glob.glob(os.path.join(ROOT, "crates/ultra-pdf/src/*.rs"))
    # These know how chapters and figures are named in documents, and tell the reader nothing.
    native = [path for path in native if os.path.basename(path) not in ("flow.rs", "refs.rs")]
    for path in sorted(native):
        text = re.split(r"#\[cfg\(test\)\]\n(?:pub )?mod tests", open(path, encoding="utf-8").read())[0]
        for line in text.split("\n"):
            if line.lstrip().startswith(("//", "*", "/*")):
                continue
            for match in re.finditer(LITERAL, line):
                # A single character is something the reader looks for in a document.
                if HAN.search(match.group(1)) and len(match.group(1)) > 1:
                    add(unescape(match.group(1)))
    return found


def tables():
    return {os.path.basename(path)[:-5]: path for path in sorted(glob.glob(os.path.join(LOCALES, "*.json")))}


def check():
    texts, problems = source(), []
    for code, path in tables().items():
        table = json.load(open(path, encoding="utf-8"))
        for text in texts:
            if not table.get(text, "").strip():
                problems.append(f"{code}: missing {text!r}")
            elif sorted(re.findall(r"\{\d+\}", text)) != sorted(re.findall(r"\{\d+\}", table[text])):
                problems.append(f"{code}: placeholders differ in {text!r} -> {table[text]!r}")
            # A word that depends on a number, {0:day|days}: the text has that number, and the word two forms.
            for part in re.findall(r"\{[^{}]*[|:][^{}]*\}", table.get(text, "")):
                form = re.fullmatch(r"(\{\d+):[^|]+\|[^|]+\}", part)
                if not form or form.group(1) + "}" not in text:
                    problems.append(f"{code}: {part} is not a number's two forms in {table[text]!r}")
        problems += [f"{code}: unknown text {text!r}" for text in table if text not in texts]
    print("\n".join(problems) if problems else f"{len(tables())} tables, {len(texts)} texts each: complete")
    return 1 if problems else 0


def prune():
    texts = source()
    for path in tables().values():
        table = json.load(open(path, encoding="utf-8"))
        kept = {text: table[text] for text in texts if text in table}
        json.dump(kept, open(path, "w", encoding="utf-8"), ensure_ascii=False, indent=2)
        open(path, "a").write("\n")


def index():
    """Writes locales/index.ts, which gives the interface every table."""
    codes = sorted(tables())
    names = {code: code.replace("-", "") for code in codes}
    lines = ["/** The tables of the interface's languages: its text in Simplified Chinese to the same in each. Written by tools/locales.py. */"]
    lines += [f'import {names[code]} from "./{code}.json";' for code in codes]
    lines += ["", "export const TABLES: Record<string, Record<string, string>> = {"]
    lines += [f'  {json.dumps(code) if "-" in code else code}: {names[code]},' if "-" in code else f"  {code}," for code in codes]
    lines += ["};", ""]
    open(os.path.join(LOCALES, "index.ts"), "w", encoding="utf-8").write("\n".join(lines))


if __name__ == "__main__":
    command = sys.argv[1] if len(sys.argv) > 1 else "check"
    if command == "list":
        print(json.dumps(source(), ensure_ascii=False, indent=0))
    elif command == "prune":
        prune()
    elif command == "index":
        index()
    else:
        sys.exit(check())
