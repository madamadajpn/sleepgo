#!/usr/bin/env python3
# Collects GoLand action ids, texts, defining jar/class and the effective macOS keymap.
# Data only: XML descriptors, keymaps and .properties — no class files are read.
import zipfile, os, re, json, sys
import xml.etree.ElementTree as ET
APP = os.path.expanduser("~/Applications/GoLand.app/Contents")
REA = sys.argv[1]  # REA extraction of intellij.platform.ide.impl.jar

def keymap(path):
    t = ET.parse(path); out = {}
    for a in t.getroot():
        ks = []
        for k in a:
            if k.tag == 'keyboard-shortcut':
                s = k.get('first-keystroke');
                if k.get('second-keystroke'): s += ', ' + k.get('second-keystroke')
                ks.append(s)
        out[a.get('id')] = ks
    return out

default = keymap(f"{REA}/keymaps/$default.xml") if os.path.exists(f"{REA}/keymaps/$default.xml") else keymap(f"{REA}/$default.xml")
macp = f"{REA}/keymaps/Mac OS X 10.5+.xml"
mac = keymap(macp)
def conv(s):  # macOS keymaps derive from $default with control <-> meta swapped
    parts = s.split(', ')
    def one(p):
        toks = p.split(' ')
        return ' '.join('meta' if t in ('control','ctrl') else 'control' if t == 'meta' else t for t in toks)
    return ', '.join(one(p) for p in parts)
effective = {k: [conv(s) for s in v] for k, v in default.items()}
effective.update(mac)
effective = {k: v for k, v in effective.items() if v}

texts = {}
for line in open(f"{REA}/messages/ActionsBundle.properties", encoding='utf-8', errors='ignore'):
    m = re.match(r'action\.([^=]+?)\.text=(.*)', line.strip())
    if m: texts[m.group(1)] = m.group(2).replace('_', '').replace('&', '').replace('\\u2026', '…')

# Action descriptors in every jar: id -> (class, jar)
actions = {}
jars = []
for root, _, files in os.walk(APP):
    for f in files:
        if f.endswith('.jar') and 'localization-' not in root: jars.append(os.path.join(root, f))
bundles = {}
for j in jars:
    rel = os.path.relpath(j, APP)
    try: z = zipfile.ZipFile(j)
    except Exception: continue
    for n in z.namelist():
        if n.endswith('.xml') and ('META-INF' in n or n.count('/') <= 1 or n.startswith('idea/')):
            try: data = z.read(n).decode('utf-8', 'ignore')
            except Exception: continue
            if '<action ' not in data: continue
            for m in re.finditer(r'<action\s+([^>]*?)/?>', data):
                attrs = dict(re.findall(r'(\w+)="([^"]*)"', m.group(1)))
                aid = attrs.get('id')
                # Prefer the platform's own definition (lib/) over plugins that re-register it.
                if aid and (aid not in actions or (rel.startswith('lib/') and not actions[aid]['jar'].startswith('lib/'))):
                    actions[aid] = {'class': attrs.get('class', ''), 'jar': rel, 'text': attrs.get('text', '')}
        elif n.startswith('messages/') and n.endswith('.properties') and not re.search(r'_[a-z]{2}(_[A-Z]{2})?\.properties$', n):
            try: data = z.read(n).decode('utf-8', 'ignore')
            except Exception: continue
            for line in data.splitlines():
                m = re.match(r'action\.([^=]+?)\.text=(.*)', line.strip())
                if m and m.group(1) not in texts: texts[m.group(1)] = m.group(2).replace('_', '').replace('&', '').replace('\\u2026', '…')
json.dump({'effective': effective, 'texts': texts, 'actions': actions}, open('goland.json', 'w'), indent=1)
print(len(effective), 'actions with macOS shortcuts;', len(actions), 'action descriptors;', len(texts), 'texts')
