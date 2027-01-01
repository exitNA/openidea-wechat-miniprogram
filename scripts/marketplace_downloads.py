"""Record official OpenIDEA marketplace index snapshots and render a static chart."""
import argparse
import csv
import io
import json
import re
from datetime import date, datetime, timezone
from email.utils import parsedate_to_datetime
from pathlib import Path
from tempfile import NamedTemporaryFile
from urllib.request import Request, urlopen

PLUGIN_ID = "exitna.wechat-miniprogram"
INDEX = "https://github.com/l0ng-ai/openidea/releases/latest/download/plugins-index.json"
CATALOG = "https://raw.githubusercontent.com/l0ng-ai/openidea/dc919e5b541399939859d1ef06b55abd9f38e0d5/docs/snippets/plugin-catalog.jsx"
FIELDS = ("as_of", "observed_at", "downloads", "version", "source")
VERSION = re.compile(r"[0-9]+\.[0-9]+\.[0-9]+")
MAX_INDEX_BYTES = 32 * 1024 * 1024


def fetch_index():
    request = Request(INDEX, headers={"User-Agent": "OpenIDEA-plugin-download-trend/1"})
    with urlopen(request, timeout=30) as response:
        data = response.read(MAX_INDEX_BYTES + 1)
        if len(data) > MAX_INDEX_BYTES:
            raise ValueError("Marketplace index exceeds size limit")
        return data, response.headers.get("Last-Modified")


def utc_time(value):
    parsed = datetime.fromisoformat(value)
    if parsed.tzinfo is None or parsed.utcoffset() != timezone.utc.utcoffset(parsed):
        raise ValueError("Expected UTC timestamp")
    return parsed


def point_time(value):
    if len(value) == 10:
        return datetime.combine(date.fromisoformat(value), datetime.min.time(), timezone.utc)
    return utc_time(value)


def snapshot(data, last_modified, now):
    index = json.loads(data)
    if not isinstance(index, dict) or not isinstance(index.get("plugins"), list):
        raise ValueError("Invalid marketplace index")
    matches = [p for p in index["plugins"] if isinstance(p, dict) and p.get("id") == PLUGIN_ID]
    if not matches:
        raise ValueError("Plugin missing from marketplace index")
    versions = []
    for p in matches:
        version, downloads = p.get("version"), p.get("downloads")
        if not isinstance(version, str) or not VERSION.fullmatch(version):
            raise ValueError("Invalid plugin version")
        if type(downloads) is not int or not 0 <= downloads <= 10**12:
            raise ValueError("Invalid marketplace download count")
        versions.append(version)
    if len(versions) != len(set(versions)) or len({p["downloads"] for p in matches}) != 1:
        raise ValueError("Ambiguous marketplace download counts")
    latest = max(matches, key=lambda p: tuple(map(int, p["version"].split("."))))
    try:
        as_of = parsedate_to_datetime(last_modified or "")
        if as_of.tzinfo is None:
            raise ValueError("Marketplace timestamp has no time zone")
        as_of = as_of.astimezone(timezone.utc)
    except (TypeError, ValueError, OverflowError) as exc:
        raise ValueError("Invalid marketplace Last-Modified") from exc
    if as_of > now:
        raise ValueError("Marketplace snapshot is in the future")
    return {
        "as_of": as_of.isoformat(),
        "observed_at": now.isoformat(timespec="seconds"),
        "downloads": latest["downloads"],
        "version": latest["version"],
        "source": INDEX,
    }


def load_history(path):
    if not path.exists():
        return []
    with path.open(newline="", encoding="utf-8") as file:
        rows = csv.DictReader(file, strict=True)
        if tuple(rows.fieldnames or ()) != FIELDS:
            raise ValueError("Invalid download history columns")
        history = []
        for row in rows:
            if None in row or any(v is None for v in row.values()):
                raise ValueError("Invalid download history row")
            if row["source"] not in (INDEX, CATALOG) or not VERSION.fullmatch(row["version"]):
                raise ValueError("Invalid download history provenance")
            if not re.fullmatch(r"[0-9]{1,13}", row["downloads"]):
                raise ValueError("Invalid download history count")
            row["downloads"] = int(row["downloads"])
            as_of = point_time(row["as_of"])
            if row["downloads"] > 10**12 or utc_time(row["observed_at"]) < as_of:
                raise ValueError("Invalid download history metadata")
            if history and as_of <= point_time(history[-1]["as_of"]):
                raise ValueError("Download history snapshots must increase")
            history.append(row)
        return history


def history_csv(history):
    stream = io.StringIO(newline="")
    writer = csv.DictWriter(stream, fieldnames=FIELDS, lineterminator="\n")
    writer.writeheader()
    writer.writerows(history)
    return stream.getvalue()


def chart(history, chinese=False):
    title = "插件市场累计下载次数" if chinese else "Cumulative marketplace downloads"
    latest = history[-1]
    start, end = point_time(history[0]["as_of"]), point_time(latest["as_of"])
    duration = max((end - start).total_seconds(), 1)
    ceiling = max(1, max(row["downloads"] for row in history))
    left = max(56, 16 + 8 * len(f"{ceiling:,}"))
    points = []
    for row in history:
        x = left + (576 - left) * (point_time(row["as_of"]) - start).total_seconds() / duration
        y = 168 - 106 * row["downloads"] / ceiling
        points.append(f"{x:.2f},{y:.2f}")
    first_date, last_date = start.date(), end.date()
    timestamp = latest["as_of"] if len(latest["as_of"]) == 10 else end.strftime("%Y-%m-%d %H:%M:%S")
    updated = f"更新于 {timestamp} UTC" if chinese else f"Updated {timestamp} UTC"
    decreases = {i for i in range(1, len(history)) if history[i]["downloads"] < history[i - 1]["downloads"]}
    markers = []
    labels = []
    for i in sorted({0, len(points) - 1} | decreases):
        x, y = points[i].split(",")
        marker = "correction" if i in decreases else "dot"
        markers.append(f'<circle class="{marker}" cx="{x}" cy="{y}" r="4" stroke-width="1.5"/>')
        if len(points) > 1 and i in (0, len(points) - 1):
            # Endpoints are at opposite horizontal edges; label no intermediate points.
            offset, anchor = (8, "start") if i == 0 else (-8, "end")
            label_y = float(y) - 9 if float(y) >= 84 else float(y) + 17
            labels.append(f'<text class="label" x="{float(x) + offset:.2f}" y="{label_y:.2f}" text-anchor="{anchor}">{history[i]["downloads"]:,}</text>')
    correction_note = ""
    if decreases:
        note = "来源数据下调（保留实测值）" if chinese else "Source-reported decrease (actual counts retained)"
        correction_note = f'<text class="label" x="316" y="205" text-anchor="middle">{note}</text>'
    # A date-only historical observation has no recoverable time of day.
    dates = (f'<text x="{left}" y="190">{first_date}</text>'
             + (f'<text x="576" y="190" text-anchor="end">{last_date}</text>'
                if first_date != last_date else ""))
    return f'''<svg xmlns="http://www.w3.org/2000/svg" width="632" height="212" viewBox="0 0 632 212" role="img" aria-labelledby="title desc">
  <title id="title">OpenIDEA · {title}</title>
  <desc id="desc">{title}: {latest["downloads"]:,} · {last_date}</desc>
  <style>
    .bg {{ fill:#ffffff; stroke:#d0d7de }} .label {{ fill:#57606a; font-family:sans-serif; font-size:12px }}
    .value {{ fill:#24292f; font-family:sans-serif; font-size:22px; font-weight:bold }} .line {{ stroke:#0969da }}
    .grid {{ stroke:#d8dee4 }} .dot {{ fill:#0969da; stroke:#ffffff }}
    .correction {{ fill:#bc4c00; stroke:#ffffff }}
    @media (prefers-color-scheme:dark) {{
      .bg {{ fill:#161b22; stroke:#30363d }} .label {{ fill:#9da7b3 }}
      .value {{ fill:#e6edf3 }} .line {{ stroke:#58a6ff }}
      .grid {{ stroke:#30363d }} .dot {{ fill:#58a6ff; stroke:#161b22 }}
      .correction {{ fill:#f0883e; stroke:#161b22 }}
    }}
  </style>
  <rect class="bg" x="0.5" y="0.5" width="631" height="211" rx="8"/>
  <g class="label">
    <text x="24" y="26">{title}</text>
    <text x="608" y="26" text-anchor="end">{updated}</text>
    <text x="{left - 12}" y="66" text-anchor="end">{ceiling:,}</text>
    <text x="{left - 12}" y="172" text-anchor="end">0</text>
    {dates}
    <text x="316" y="190" text-anchor="middle">UTC</text>
  </g>
  <text class="value" x="24" y="50">{latest["downloads"]:,}</text>
  <path class="grid" d="M{left} 62H576 M{left} 168H576" fill="none"/>
  <polyline class="line" points="{' '.join(points)}" fill="none" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"/>
  {" ".join(markers)}
  {" ".join(labels)}
  {correction_note}
</svg>
'''


def save(path, content):
    with NamedTemporaryFile(mode="w", encoding="utf-8", newline="", dir=path.parent, delete=False) as file:
        temporary = Path(file.name)
        file.write(content)
    try:
        temporary.replace(path)
    finally:
        temporary.unlink(missing_ok=True)


def update(directory, now=None):
    now = now or datetime.now(timezone.utc)
    history_path = directory / "downloads.csv"
    image_path = directory / "downloads.svg"
    chinese_path = directory / "downloads.zh-CN.svg"
    if any(path.is_symlink() for path in (history_path, image_path, chinese_path)):
        raise ValueError("Unexpected data file symlink")
    history = load_history(history_path)
    point = snapshot(*fetch_index(), now)
    if history:
        previous = history[-1]
        if point_time(point["as_of"]) < point_time(previous["as_of"]):
            return False
        if point["as_of"] == previous["as_of"]:
            if any(point[key] != previous[key] for key in ("downloads", "version", "source")):
                raise ValueError("Conflicting data for the same marketplace snapshot")
            return False
    history.append(point)
    csv_text, svg_text, chinese_text = history_csv(history), chart(history), chart(history, chinese=True)
    save(history_path, csv_text)
    save(image_path, svg_text)
    save(chinese_path, chinese_text)
    print(f'{point["as_of"]}: {point["downloads"]} downloads')
    return True


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path, help="Existing marketplace-stats checkout")
    args = parser.parse_args()
    update(args.directory)
