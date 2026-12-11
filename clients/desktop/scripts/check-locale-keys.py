#!/usr/bin/env python3
"""Lists translation keys used by the desktop app that don't resolve in en, fr
or ar, using the same lookup as crates/core/src/i18n.rs. Exits 1 if any are
missing. Run from anywhere: python3 clients/desktop/scripts/check-locale-keys.py
"""
import glob
import json
import os
import re
import sys

CLIENTS = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
LANGS = ("en", "fr", "ar")
CALL = re.compile(r'\bt(?:_args|_count)?\(\s*"([A-Za-z]\w*\.[\w.]+)"')
FIELD = re.compile(r'(?:label|title):\s*(?:Some\()?"([A-Za-z]\w*\.[\w.]+)"')


def catalog(lang):
    tree = {}
    roots = ["app/src/locales", "desktop/locales"] + sorted(
        glob.glob(os.path.join(CLIENTS, "app/src/modules/*/locales"))
    )
    for root in roots:
        for path in sorted(glob.glob(os.path.join(CLIENTS, root, lang, "*.json"))):
            ns = os.path.basename(path)[:-5]
            with open(path, encoding="utf-8") as f:
                data = json.load(f)
            if isinstance(tree.get(ns), dict) and isinstance(data, dict):
                tree[ns].update(data)
            else:
                tree[ns] = data
    return tree


def resolves(tree, key):
    for candidate in (key, f"{key}_one", f"{key}_other"):
        node = tree
        for part in candidate.split("."):
            node = node.get(part) if isinstance(node, dict) else None
        if isinstance(node, str):
            return True
    return False


def main():
    trees = {lang: catalog(lang) for lang in LANGS}
    missing = 0
    for src in sorted(glob.glob(os.path.join(CLIENTS, "desktop/**/src/**/*.rs"), recursive=True)):
        with open(src, encoding="utf-8") as f:
            text = f.read()
        for key in sorted(set(CALL.findall(text)) | set(FIELD.findall(text))):
            absent = [lang for lang in LANGS if not resolves(trees[lang], key)]
            if absent:
                missing += 1
                print(f"{os.path.relpath(src, CLIENTS)}: {key} (missing: {', '.join(absent)})")
    print(f"{missing} missing translation key(s)")
    return 1 if missing else 0


if __name__ == "__main__":
    sys.exit(main())
