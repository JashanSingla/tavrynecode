"""Draw the README benchmark from the published Windows comparison results.

    python tools/bench/chart.py [path/to/idle.json] [path/to/rendered.json]

Writes assets/benchmarks/benchmark-light.svg and benchmark-dark.svg (GitHub shows one
or the other through <picture>), and prints the README's exact-numbers table.

The design follows what the best benchmark charts share (esbuild, uv, Ruff, Bun, Deno,
pnpm and others): one small panel per metric with its unit and "lower is better", the
same editor order in every panel, horizontal bars on a linear axis from zero, the
exact value at each bar's end, the subject set apart by weight and one accent colour,
a transparent background, and the method, versions and machine written underneath.
"""

import json, os, statistics, sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
OUT = os.path.join(ROOT, "assets", "benchmarks")

# (key, title, unit, decimals)
METRICS = [
    ("rendered_ms", "Time until the test file is on screen", "ms", 0),
    ("total_ws_mb", "RAM in use with no file open", "MiB", 1),
    ("commit_mb", "Memory reserved", "MiB", 1),
    ("cpu_pct", "CPU while idle", "% of one core", 2),
    ("processes", "Processes running", "", 0),
    ("disk_mb", "Size on disk", "MiB", 1),
]

THEMES = {
    # Text tuned to GitHub's light and dark canvases; bars read on both.
    "light": {"text": "#1f2328", "muted": "#59636e", "grid": "rgba(127,127,127,0.25)", "accent": "#9a6533", "other": "#818b95"},
    "dark": {"text": "#e6edf3", "muted": "#9198a1", "grid": "rgba(127,127,127,0.25)", "accent": "#d0a070", "other": "#6e7681"},
}

FONT = "-apple-system, BlinkMacSystemFont, 'Segoe UI', 'Noto Sans', Helvetica, Arial, sans-serif"


def short_version(v):
    """'1.27.0+stable.386.c84af5b' -> '1.27.0'."""
    return v.split("+")[0].strip()


def read_results(name):
    with open(os.path.join(HERE, name), encoding="utf-8-sig") as f:
        data = json.load(f)
    if "VS Code window_ms was corrected" in data.get("method", ""):
        raise ValueError("The November archive estimates VS Code workbench readiness. Use a measured comparison file.")
    return data


def read_comparison(idle="windows-2026-12-09-comparison.json", rendered="windows-2026-12-09-rendered.json"):
    data = read_results(idle)
    render_data = read_results(rendered)
    render_apps = {app["name"]: app for app in render_data["apps"]}
    for app in data["apps"]:
        render_app = render_apps[app["name"]]
        if app["sha256"] != render_app["sha256"]:
            raise ValueError(f'{app["name"]} must use the same binary in both reports.')
        app["render_runs"] = render_app["runs"]
    data["render_date"] = render_data["date"]
    return data


def run_values(app, key):
    runs = app["render_runs"] if key == "rendered_ms" else app["runs"]
    return [run[key] for run in runs if run.get(key) is not None]


def median_of(app, key):
    if key == "disk_mb":
        return app["disk_mb"]
    values = run_values(app, key)
    return statistics.median(values) if values else None


def fmt(v, dec):
    if v is None:
        return "n/a"
    if dec == 0:
        return f"{v:,.0f}"
    return f"{v:,.{dec}f}"


def esc(s):
    return s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


def panel(x, y, w, metric, apps, t, subject):
    key, title, unit, dec = metric
    values = [(a["name"], median_of(a, key)) for a in apps]
    top = max((v for _, v in values if v), default=1)
    label_w, row_h, bar_h = 92, 26, 14
    plot_w = w - label_w - 150
    parts = []
    sub = f"{unit}, lower is better" if unit else "lower is better"
    if key == "rendered_ms":
        sub = "ms until the test file is visible"
    parts.append(f'<text x="{x}" y="{y + 14}" font-size="13.5" font-weight="600" fill="{t["text"]}">{esc(title)}</text>')
    parts.append(f'<text x="{x}" y="{y + 31}" font-size="11.5" fill="{t["muted"]}">{esc(sub)}</text>')
    gy = y + 44
    # Gridlines at 0, 50%, 100% of the largest value (linear axis from zero).
    for f in (0, 0.5, 1):
        gx = x + label_w + plot_w * f
        parts.append(f'<line x1="{gx:.1f}" y1="{gy - 4}" x2="{gx:.1f}" y2="{gy + row_h * len(values) - 6}" stroke="{t["grid"]}" stroke-width="1"/>')
    for i, (name, v) in enumerate(values):
        ry = gy + i * row_h
        me = name == subject
        weight = "700" if me else "400"
        parts.append(f'<text x="{x}" y="{ry + 11}" font-size="12.5" font-weight="{weight}" fill="{t["text"]}">{esc(name)}</text>')
        bw = plot_w * (v or 0) / top
        color = t["accent"] if me else t["other"]
        parts.append(f'<rect x="{x + label_w}" y="{ry}" width="{bw:.1f}" height="{bar_h}" rx="2" fill="{color}"/>')
        val = fmt(v, dec)
        if v is not None and unit:
            val += "%" if unit == "% of one core" else f" {unit}"
        parts.append(f'<text x="{x + label_w + bw + 6:.1f}" y="{ry + 11}" font-size="12" font-weight="{weight}" fill="{t["text"]}">{esc(val)}</text>')
    return "\n".join(parts), gy + row_h * len(values)


def svg(data, theme, subject="Tavryne Code"):
    t = THEMES[theme]
    apps = data["apps"]
    width, col_w, gap = 900, 430, 40
    out, y, h = [], 8, 0
    for i in range(0, len(METRICS), 2):
        row_bottom = y
        for j, m in enumerate(METRICS[i:i + 2]):
            p, bottom = panel(8 + j * (col_w + gap), y, col_w, m, apps, t, subject)
            out.append(p)
            row_bottom = max(row_bottom, bottom)
        y = row_bottom + 26
    m = data["machine"]
    versions = " · ".join(f'{a["name"]} {short_version(a["version"])}' for a in apps)
    foot = [
        f'{m["os"]} · {m["cpu"]} · {m["ram_gb"]:g} GiB RAM',
        versions,
        f'File render {data["render_date"]} · idle resources {data["date"]} · medians per editor',
        "File render checks the text on screen. RAM includes shared pages. See the README for raw runs.",
    ]
    for k, line in enumerate(foot):
        out.append(f'<text x="8" y="{y + k * 17}" font-size="11.5" fill="{t["muted"]}">{esc(line)}</text>')
    h = y + len(foot) * 17
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{h}" viewBox="0 0 {width} {h}" font-family="{FONT}">\n'
            f'<title>Tavryne Code, Zed and VS Code: start-up, memory, CPU, processes and size</title>\n'
            + "\n".join(out) + "\n</svg>\n")


def table(data):
    apps = data["apps"]
    head = "| | " + " | ".join(f'{a["name"]} {short_version(a["version"])}' for a in apps) + " |"
    rows = [head, "| --- |" + " --- |" * len(apps)]
    for key, title, unit, dec in METRICS:
        cells = []
        for a in apps:
            v = median_of(a, key)
            vals = [] if key == "disk_mb" else run_values(a, key)
            if not vals:
                cells.append(fmt(v, dec))
                continue
            lo, hi = min(vals), max(vals)
            cells.append(f"{fmt(v, dec)} ({fmt(lo, dec)} to {fmt(hi, dec)})" if lo != hi else fmt(v, dec))
        u = f" ({unit})" if unit else ""
        rows.append(f"| {title}{u} | " + " | ".join(cells) + " |")
    return "\n".join(rows)


def main():
    data = read_comparison(*(os.path.abspath(path) for path in sys.argv[1:]))
    os.makedirs(OUT, exist_ok=True)
    for theme in THEMES:
        with open(os.path.join(OUT, f"benchmark-{theme}.svg"), "w", encoding="utf-8", newline="\n") as f:
            f.write(svg(data, theme))
    print(table(data))


if __name__ == "__main__":
    main()
