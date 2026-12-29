"""Collects the licence texts of everything built into the app. Run after changing dependencies:
python packaging/licenses.py"""
import json, pathlib, re, subprocess

root = pathlib.Path(__file__).resolve().parent.parent
meta = json.loads(subprocess.check_output(["cargo", "metadata", "--format-version", "1", "--locked"], cwd=root))
texts, missing = {}, []
for p in sorted(meta["packages"], key=lambda p: (p["name"], p["version"])):
    if p["source"] is None:
        continue
    name = f'{p["name"]} {p["version"]} ({p["license"] or "see text"})'
    folder = pathlib.Path(p["manifest_path"]).parent
    files = [f for f in sorted(folder.rglob("*")) if f.is_file() and re.match(r"(licen[cs]e|copying|notice|copyright|ofl|ufl|unlicense)", f.name, re.I)
             and f.suffix.lower() not in (".rs", ".py", ".html", ".json", ".toml")]
    if not files:
        missing.append(name + "  " + (p["repository"] or ""))
    for f in files:
        texts.setdefault("\n".join(l.rstrip() for l in f.read_text("utf-8", "replace").splitlines()).strip(), []).append(name)
line = "\n" + "=" * 78 + "\n"
out = "SloppCrop is built with the open-source packages below. Thank you to everyone who made them.\n"
for text, names in sorted(texts.items(), key=lambda t: t[1][0]):
    out += line + "\n".join(dict.fromkeys(names)) + line + text + "\n"
out += line + "These name their licence but come without a copy of the text:" + line + "\n".join(missing) + "\n"
(root / "THIRD-PARTY-LICENSES.txt").write_text(out, "utf-8", newline="\n")
print(len(texts), "texts,", len(missing), "without")
