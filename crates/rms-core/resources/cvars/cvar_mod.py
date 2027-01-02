"""Build CVarSliders_9999999_P from the LatTest template and cvars.txt. Put beside rivals-cli.exe and run with the game closed."""
import json, os, shutil, subprocess, sys, tempfile
HERE = os.path.dirname(os.path.abspath(__file__))
TEMPLATE, MOD = "_LatTest_9999999_P", "CVarSliders_9999999_P"
SLOTS = [("FOV_Camera", "lat_maxfps"), ("FOV_Camera_2", "lat_ofslag"), ("FOV_Camera_3", "lat_gtsync"), ("FOV_Camera_4", "lat_finish"), ("FOV_Camera_5", "lat_vsyint")]
HANDLER, WATCHER, ROWS = "/Game/FOV/BP_FovSettingsHandler", "/Game/FOV/WBP_FOVMatchWatcher", "/Game/FOV/Settings/FOV_SettingsRows"
LIB = "CallMath /Script/Engine.KismetSystemLibrary:"
STR = "CallMath /Script/Engine.KismetStringLibrary:"
FILE = "CallMath /Script/Marvel.MarvelFileUtil:"

def read_list():
    out = []
    for line in open(os.path.join(HERE, "cvars.txt"), encoding="utf-8-sig"):
        line = line.split("#")[0].strip()
        if not line: continue
        name, label, lo, hi, step, reset = [x.strip() for x in line.split("|")]
        if not name.replace(".", "").replace("_", "").isalnum() or '"' in label: sys.exit("bad line: " + line)
        out.append((name, label, float(lo), float(hi), float(step), float(reset)))
    if not out: sys.exit("cvars.txt needs at least 1 CVar")
    return out

def main():
    game = sys.argv[1] if len(sys.argv) > 1 else r"C:\Program Files (x86)\Steam\steamapps\common\MarvelRivals"
    mods = os.path.join(game, "MarvelGame\\Marvel\\Content\\Paks", "~mods")
    if not os.path.isdir(mods): sys.exit('Run: py cvar_mod.py "<your MarvelRivals folder>"')
    exe = os.environ.get("RIVALS_CLI") or os.path.join(HERE, "rivals-cli.exe")
    def cli(*a):
        maps = [os.path.join(HERE, f) for f in os.listdir(HERE) if f.lower().endswith(".usmap")]
        usmap = ["--usmap", maps[0]] if maps else []   # without one, rivals-cli uses the one set in the toolkit app
        r = subprocess.run([exe, "--game-root", game, *usmap, *a], capture_output=True, text=True, encoding="utf-8")
        if r.returncode: sys.exit(f"rivals-cli {a[1]} failed:\n{r.stdout}{r.stderr}")
        return r.stdout
    cvars = read_list()
    for ext in (".pak", ".ucas", ".utoc"):   # always start from a clean template
        shutil.copy(os.path.join(HERE, TEMPLATE + ext), os.path.join(mods, MOD + ext))
    tmp = tempfile.mkdtemp()
    def write(asset, func, text):
        f = os.path.join(tmp, func + ".txt")
        open(f, "w", encoding="utf-8", newline="\n").write(text)
        cli("asset", "assemble-script", asset, "--from", MOD, "--into", MOD, "--export", func, "--text-file", f, "--allow-unchecked")
    # the template has 5 slider rows; more are copies of the last one (experimental)
    slots = SLOTS + [(f"FOV_Camera_{i}", f"cvm_{i}") for i in range(6, len(cvars) + 1)]
    apply_, get, default, start = [], ["Let LocalOutVariable(ReturnValue) = 0.0f"], ["Let LocalOutVariable(ReturnValue) = 0.0f"], []
    for n, ((name, _, _, _, _, reset), (_, key)) in enumerate(zip(cvars, slots)):
        skip = f'Jump @s{n} unless {STR}EqualEqual_StrStr(LocalVariable(SettingKey), "{key}")'
        cmd = f'{STR}Concat_StrStr("{name} ", {STR}Conv_DoubleToString(CallMath /Script/Engine.KismetMathLibrary:Conv_FloatToDouble(LocalVariable(Value))))'
        save = f"CVM_{name}.txt"
        apply_ += [skip, f"{LIB}ExecuteConsoleCommand(LocalVariable(Object), {cmd}, NoObject)", f'{FILE}SaveToFile("{save}", {cmd}, True)', f"@s{n}:"]
        get += [skip, f'Let LocalOutVariable(ReturnValue) = {LIB}GetConsoleVariableFloatValue("{name}")', f"@s{n}:"]
        default += [skip, f"Let LocalOutVariable(ReturnValue) = {reset}f", f"@s{n}:"]
        start.append(f'{LIB}ExecuteConsoleCommand(Self, {FILE}LoadFromFile("{save}"), NoObject)')
    end = ["Return LocalOutVariable(ReturnValue)", "EndOfScript", ""]
    write(HANDLER, "BP_OnApply", "\n".join(apply_ + ["Return Nothing", "EndOfScript", ""]))
    write(HANDLER, "BP_GetCurrentValue", "\n".join(get + end))
    write(HANDLER, "BP_GetDefaultValue", "\n".join(default + end))
    old = cli("asset", "script", WATCHER, "--from", MOD, "--export", "Construct", "--as-text")
    write(WATCHER, "Construct", "\n".join(start) + "\n" + old)   # re-apply saved values when a match loads
    OPT = "OptionRange_18_7EF652294079F65CEA4DCD821B1190D8"
    ENTRY, DESC, HIDE = "EntryName_42_CA135DB54CD36633CACF8B973F4ADDBE", "EntryDesc_43_60298969423A3B4397C8B1AC04465C7A", "Hiden_61_AC999F314E553825858D2AB61FB8ED0D"
    edits = []
    def put(row, path, value=None, text=None):   # the edit file takes every value as text
        t = text if text is not None else ("true" if value is True else "false" if value is False else str(value))
        edits.append({"export": "FOV_SettingsRows", "row": row, "path": path, "op": "set", "text": t})
    text = lambda s: 'INVTEXT("%s")' % s
    put("FOV_Section", ENTRY, text=text("CVARS"))
    for n, (row, key) in enumerate(slots):
        if n >= len(cvars): put(row, HIDE, value=True); continue
        name, label, lo, hi, step, _ = cvars[n]
        if n >= len(SLOTS): put(row, "SettingKey_68_0DB8655446533DC0900087968354D48F", text=key)
        put(row, ENTRY, text=text(label)); put(row, DESC, text=text(name))
        put(row, OPT + ".MinValue", value=lo); put(row, OPT + ".MaxValue", value=hi); put(row, OPT + ".Step", value=step)
        put(row, OPT + ".bIsInt", value=all(x.is_integer() for x in (lo, hi, step)))
    rows = [{"object": "FOV_SettingsRows", "op": "duplicate", "source": SLOTS[-1][0], "name": row} for row, _ in slots[len(SLOTS):]]
    ef = os.path.join(tmp, "rows.json")
    json.dump({"asset": ROWS, "from": MOD, "into": MOD, "overwrite": True, "edits": {"rows": rows, "paths": edits}}, open(ef, "w"))
    cli("asset", "apply", ef)
    print(f"Built {MOD} with {len(cvars)} sliders.")
    if os.path.exists(os.path.join(mods, TEMPLATE + ".pak")): print("Remove", TEMPLATE, "from ~mods: the two clash.")

main()
