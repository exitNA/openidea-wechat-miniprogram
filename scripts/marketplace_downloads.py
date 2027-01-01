"""Record official OpenIDEA marketplace index snapshots and render a static chart."""
import argparse
import csv
import io
import json
import math
import re
from datetime import date, datetime, timedelta, timezone
from email.utils import parsedate_to_datetime
from pathlib import Path
from tempfile import NamedTemporaryFile
from urllib.request import Request, urlopen

PLUGIN_ID = "exitna.wechat-miniprogram"
INDEX = "https://github.com/l0ng-ai/openidea/releases/latest/download/plugins-index.json"
CATALOG = "https://raw.githubusercontent.com/l0ng-ai/openidea/dc919e5b541399939859d1ef06b55abd9f38e0d5/docs/snippets/plugin-catalog.jsx"
FIELDS = ("as_of", "observed_at", "downloads", "version", "source")
VERSION = re.compile(r"[0-9]+\.[0-9]+\.[0-9]+")
HISTORICAL_INDEX = re.compile(r"https://github\.com/l0ng-ai/openidea/releases/download/v[0-9]+\.[0-9]+\.[0-9]+/plugins-index\.json")
MAX_INDEX_BYTES = 32 * 1024 * 1024


def fetch_index():
    request = Request(INDEX, headers={"User-Agent": "OpenIDEA-plugin-download-trend/1"})
    with urlopen(request, timeout=30) as response:
        data = response.read(MAX_INDEX_BYTES + 1)
        if len(data) > MAX_INDEX_BYTES:
            raise ValueError("Marketplace index exceeds size limit")
        return data, response.headers.get("Last-Modified")


def utc_time(value):
    parsed = datetime.fromisoformat(value[:-1] + "+00:00" if value.endswith("Z") else value)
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
            source = row["source"]
            if (source not in (INDEX, CATALOG) and not HISTORICAL_INDEX.fullmatch(source)) or not VERSION.fullmatch(row["version"]):
                raise ValueError("Invalid download history provenance")
            # The pinned catalog supplies a date, not a timestamp. Official release
            # assets supply the exact Last-Modified time; never infer one for the catalog.
            if (source == CATALOG) != (len(row["as_of"]) == 10):
                raise ValueError("Invalid download history time precision")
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


def pchip_controls(points):
    """Shape-preserving piecewise cubic Hermite interpolation (Fritsch-Butland)."""
    if len(points) < 2:
        return []
    widths = [b[0] - a[0] for a, b in zip(points, points[1:])]
    if any(width <= 0 for width in widths):
        raise ValueError("Chart points must have increasing timestamps")
    secants = [(b[1] - a[1]) / width for a, b, width in zip(points, points[1:], widths)]

    def endpoint(h0, h1, d0, d1):
        slope = ((2 * h0 + h1) * d0 - h0 * d1) / (h0 + h1)
        if slope * d0 <= 0:
            return 0
        if d0 * d1 < 0 and abs(slope) > 3 * abs(d0):
            return 3 * d0
        return slope

    if len(points) == 2:
        slopes = secants * 2
    else:
        slopes = [endpoint(widths[0], widths[1], secants[0], secants[1])]
        for i in range(1, len(points) - 1):
            left, right = secants[i - 1:i + 1]
            if left * right <= 0:
                slopes.append(0)
            else:
                w1 = 2 * widths[i] + widths[i - 1]
                w2 = widths[i] + 2 * widths[i - 1]
                slopes.append((w1 + w2) / (w1 / left + w2 / right))
        slopes.append(endpoint(widths[-1], widths[-2], secants[-1], secants[-2]))
    return [
        ((a[0] + width / 3, a[1] + slopes[i] * width / 3),
         (b[0] - width / 3, b[1] - slopes[i + 1] * width / 3), b)
        for i, (a, b, width) in enumerate(zip(points, points[1:], widths))
    ]


def smooth_path(points):
    def coordinate(point):
        return f"{point[0]:.6f},{point[1]:.6f}"
    return "M" + coordinate(points[0]) + " " + " ".join(
        "C" + " ".join(map(coordinate, segment)) for segment in pchip_controls(points)
    )


def chart(history, chinese=False):
    # A precise index supersedes date-only chart points on the same UTC date;
    # both observations remain in CSV, so no intraday order is fabricated.
    precise_dates = {point_time(row["as_of"]).date() for row in history if len(row["as_of"]) != 10}
    history = [row for row in history if len(row["as_of"]) != 10 or point_time(row["as_of"]).date() not in precise_dates]
    title = "累计下载次数" if chinese else "Cumulative downloads"
    latest = history[-1]
    start, end = point_time(history[0]["as_of"]), point_time(latest["as_of"])
    first_date, last_date = start.date(), end.date()
    base = datetime.combine(first_date, datetime.min.time(), timezone.utc)
    days = (last_date - first_date).days + 1
    duration = days * 86400
    maximum = max(1, max(row["downloads"] for row in history))
    rough = max(1, maximum / 4)
    magnitude = 10 ** math.floor(math.log10(rough))
    step = int(next(n * magnitude for n in (1, 2, 5, 10) if n * magnitude >= rough))
    ceiling = math.ceil(maximum / step) * step
    left, right, top, bottom = 62, 568, 54, 286
    value = f'{latest["downloads"]:,}'
    # Reserve horizontal room for a long endpoint label.
    font_size = min(23, max(13, 220 // len(value)))
    right = min(right, 620 - 9 - math.ceil(font_size * .60 * len(value)))

    def x_at(when):
        return left + (right - left) * (when - base).total_seconds() / duration

    def y_at(count):
        return bottom - (bottom - top) * count / ceiling

    def axis_number(count):
        for unit, scale in (("T", 10**12), ("B", 10**9), ("M", 10**6), ("k", 1000)):
            if count >= scale:
                return f"{count / scale:g}{unit}"
        return str(count)

    points = [(x_at(point_time(row["as_of"])), y_at(row["downloads"])) for row in history]
    timestamp = latest["as_of"] if len(latest["as_of"]) == 10 else end.strftime("%Y-%m-%d %H:%M:%S")
    display_time = last_date.strftime("%m-%d") if len(latest["as_of"]) == 10 else end.strftime("%m-%d %H:%M")
    updated = ("更新 " if chinese else "Updated ") + display_time + " UTC"
    exact_update = ("更新于 " if chinese else "Updated ") + timestamp + " UTC"
    note = (f"{exact_update} · 官方索引每日累计包下载（非安装／用户），缓存可能延迟" if chinese else
            f"{exact_update} · Official index, daily cumulative package downloads (not installs/users); cache may lag.")
    decreases = {i for i in range(1, len(history)) if history[i]["downloads"] < history[i - 1]["downloads"]}
    if decreases:
        note += " · 来源数据下调" if chinese else " · Source-reported decrease"
        updated += " · 数据下调" if chinese else " · Source correction"
    grid = "".join(
        f'<line class="grid" x1="{left}" y1="{y_at(count):.6f}" x2="{right}" y2="{y_at(count):.6f}"/>'
        f'<text class="tick" x="{left - 12}" y="{y_at(count) + 4:.6f}" text-anchor="end">{axis_number(count)}</text>'
        for count in range(0, ceiling + 1, step)
    )
    # At most six ticks over the actual span. Dates between observations are
    # axis labels only, not additional samples.
    number_of_ticks = min(5 if days > 365 else 6, days)
    offsets = [round(i * (days - 1) / max(1, number_of_ticks - 1)) for i in range(number_of_ticks)]
    date_format = "%Y/%m/%d" if days > 365 else "%m/%d"
    dates = "".join(
        f'<text class="tick date" x="{x_at(base + timedelta(days=offset)):.6f}" y="{bottom + 24}" text-anchor="middle">'
        f'{(base + timedelta(days=offset)).strftime(date_format)}</text>'
        for offset in offsets
    )
    markers = []
    for i, (x, y) in enumerate(points):
        marker = "correction" if i in decreases else "dot"
        markers.append(f'<circle class="{marker}" cx="{x:.6f}" cy="{y:.6f}" r="{4 if i == len(points)-1 else 2.75}"/>')
    final_x, final_y = points[-1]
    return f'''<svg xmlns="http://www.w3.org/2000/svg" width="632" height="340" viewBox="0 0 632 340" role="img" aria-labelledby="title desc">
  <title id="title">OpenIDEA · {title}</title>
  <desc id="desc">{title}: {value} · {last_date} · {note}</desc>
  <style>
    text {{font-family:system-ui,sans-serif}}
    .heading {{fill:#24292f;font-size:15px;font-weight:600}}
    .tick {{fill:#57606a;font-size:12px}} .meta {{fill:#6e7781;font-size:11px}}
    .value {{fill:#0969da;font-weight:600;font-size:{font_size}px}}
    .grid {{stroke:#eaeef2;stroke-width:1}} .axis {{stroke:#b1bac4;stroke-width:1}}
    .series {{stroke:#0969da;stroke-width:2.4;fill:none;stroke-linecap:round;stroke-linejoin:round}}
    .dot {{fill:#0969da;stroke:#fff;stroke-width:1.6}} .correction {{fill:#bc4c00;stroke:#fff;stroke-width:1.6}}
    @media(prefers-color-scheme:dark) {{
      .heading {{fill:#e6edf3}} .tick,.meta {{fill:#8b949e}}
      .grid {{stroke:#21262d}} .axis {{stroke:#484f58}} .value {{fill:#58a6ff}}
      .series {{stroke:#58a6ff}} .dot {{fill:#58a6ff;stroke:#0d1117}}
      .correction {{fill:#f0883e;stroke:#0d1117}}
    }}
  </style>
  <text class="heading" x="{left}" y="26">{title}</text><text class="meta" x="{right}" y="26" text-anchor="end">{updated}</text>
  {grid}
  <path class="axis" d="M{left} {top}V{bottom}H{right}" fill="none"/>{dates}
  <path class="series" d="{smooth_path(points)}"/>
  {" ".join(markers)}
  <text class="value" x="{final_x + 9:.6f}" y="{final_y - 10:.6f}">{value}</text>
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
        point_timestamp = point_time(point["as_of"])
        previous_timestamp = point_time(previous["as_of"])
        if point_timestamp < previous_timestamp:
            return False
        if point_timestamp == previous_timestamp:
            # Two official release-index URLs may refer to the same snapshot.
            # Preserve the original source; the catalog's date is not an exact time.
            if previous["source"] == CATALOG or any(point[key] != previous[key] for key in ("downloads", "version")):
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
