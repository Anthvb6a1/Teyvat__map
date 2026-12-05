"""
Prefetch all Teyvat Interactive Map tiles into the local disk cache used by test.py.

Usage examples:
    python prefetch_tiles.py --dry-run
    python prefetch_tiles.py --workers 20
    python prefetch_tiles.py --zooms -4 -3 -2
"""

from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor, as_completed
import math
import os
from pathlib import Path
import sys
import threading
import time

import requests

# ============================================================
# CONFIG (matches test.py)
# ============================================================
MAP_ID = 2
TILE_SIZE = 256
TILE_FORMAT = "webp"
MIN_VALID_TILE_BYTES = 100

HEADERS = {
    "Referer": "https://act.hoyolab.com/",
    "User-Agent": (
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) "
        "AppleWebKit/537.36 (KHTML, like Gecko) "
        "Chrome/122.0 Safari/537.36"
    ),
}

API_BASE = "https://sg-public-api-static.hoyolab.com/common/map_user/ys_obc"
API_INFO = f"{API_BASE}/v1/map/info"
TILE_BASE_FMT = "https://act-webstatic.hoyoverse.com/map_manage/map/{map_id}/{version}/"
CACHE_ROOT = Path.home() / ".cache" / "teyvat_map"

FALLBACK_VERSION = "bd70cde160dbd523926208d9fa8961a1"
FALLBACK_TOTAL = (16384, 16384)
FALLBACK_MIN_Z = -6
FALLBACK_MAX_Z = 0

MAX_RETRIES = 3
REQUEST_TIMEOUT = 15

_thread_local = threading.local()


def _get_session() -> requests.Session:
    """Return a per-thread requests.Session configured with map headers."""
    sess = getattr(_thread_local, "session", None)
    if sess is None:
        sess = requests.Session()
        sess.headers.update(HEADERS)
        _thread_local.session = sess
    return sess


def _request_with_retry(method: str, url: str) -> requests.Response | None:
    """Perform an HTTP request with retry and backoff on transient errors."""
    sess = _get_session()
    for attempt in range(MAX_RETRIES):
        try:
            resp = sess.request(method, url, timeout=REQUEST_TIMEOUT)
            if resp.status_code == 429 or resp.status_code >= 500:
                if attempt + 1 < MAX_RETRIES:
                    time.sleep(0.5 * (2 ** attempt))
                    continue
            return resp
        except requests.RequestException:
            if attempt + 1 < MAX_RETRIES:
                time.sleep(0.5 * (2 ** attempt))
                continue
            return None
    return None


def fetch_map_meta(map_id: int) -> tuple[tuple[int, int], str, int, int]:
    """Fetch (total_size, map_version, min_zoom, max_zoom) from API_INFO."""
    try:
        r = requests.get(
            API_INFO,
            params={"map_id": map_id, "app_sn": "ys_obc", "lang": "vi-vn"},
            headers=HEADERS,
            timeout=REQUEST_TIMEOUT,
        )
        r.raise_for_status()
        info = r.json()["data"]["info"]["detail_v2"]
        total_size = (int(info["total_size"][0]), int(info["total_size"][1]))
        version = str(info["map_version"])
        min_z = int(info.get("min_zoom", FALLBACK_MIN_Z))
        max_z = int(info.get("max_zoom", FALLBACK_MAX_Z))
        return total_size, version, min_z, max_z
    except Exception as exc:
        print(f"[WARN] Failed to fetch API_INFO ({exc}); using fallback metadata.")
        return FALLBACK_TOTAL, FALLBACK_VERSION, FALLBACK_MIN_Z, FALLBACK_MAX_Z


def tile_url(tile_base: str, tx: int, ty: int, tz: int) -> str:
    """Build the remote tile URL matching test.py's naming convention."""
    z_str = ("N" if tz < 0 else "P") + str(abs(tz))
    return f"{tile_base}{tx}_{ty}_{z_str}.{TILE_FORMAT}"


def tile_cache_path(cache_dir: Path, tz: int, tx: int, ty: int) -> Path:
    """Build the local cache path matching MapWidget._tile_cache_path."""
    return cache_dir / str(tz) / f"{tx}_{ty}.{TILE_FORMAT}"


def write_bytes_atomic(path: Path, data: bytes) -> None:
    """Atomically write tile bytes to disk using a per-thread temp file."""
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp_path = path.with_name(f"{path.name}.{threading.get_ident()}.tmp")
    try:
        tmp_path.write_bytes(data)
        os.replace(tmp_path, path)
    finally:
        if tmp_path.exists():
            try:
                tmp_path.unlink()
            except OSError:
                pass


def grid_dimensions(total_size: tuple[int, int], tz: int) -> tuple[int, int]:
    """Return valid (grid_x, grid_y) tile counts at zoom level tz."""
    scale = 2 ** tz
    grid_x = math.ceil(total_size[0] / TILE_SIZE * scale)
    grid_y = math.ceil(total_size[1] / TILE_SIZE * scale)
    return grid_x, grid_y


def _is_cached_valid(path: Path) -> bool:
    """Return True if path exists and exceeds MIN_VALID_TILE_BYTES."""
    try:
        return path.exists() and path.stat().st_size > MIN_VALID_TILE_BYTES
    except OSError:
        return False


def _process_target_tile(
    tile_base: str,
    cache_dir: Path,
    tz: int,
    tx: int,
    ty: int,
    force: bool,
) -> tuple[int, int, str, int]:
    """Ensure a target-zoom tile is cached if non-empty; return (tx, ty, status, nbytes)."""
    path = tile_cache_path(cache_dir, tz, tx, ty)
    if not force and _is_cached_valid(path):
        return tx, ty, "cached", 0

    url = tile_url(tile_base, tx, ty, tz)
    resp = _request_with_retry("GET", url)
    if resp is None:
        return tx, ty, "failed", 0

    if resp.status_code == 404:
        return tx, ty, "empty", 0

    if resp.ok:
        content = resp.content
        if len(content) > MIN_VALID_TILE_BYTES:
            try:
                write_bytes_atomic(path, content)
                return tx, ty, "downloaded", len(content)
            except OSError:
                return tx, ty, "failed", 0
        return tx, ty, "empty", 0

    return tx, ty, "failed", 0


def _probe_ancestor_tile(
    tile_base: str,
    cache_dir: Path,
    tz: int,
    tx: int,
    ty: int,
) -> tuple[int, int, str]:
    """Check via cache or HEAD whether an ancestor tile is non-empty."""
    path = tile_cache_path(cache_dir, tz, tx, ty)
    if _is_cached_valid(path):
        return tx, ty, "non_empty"

    url = tile_url(tile_base, tx, ty, tz)
    resp = _request_with_retry("HEAD", url)
    if resp is None:
        return tx, ty, "failed"
    if resp.status_code == 404:
        return tx, ty, "empty"
    if resp.ok:
        try:
            content_len = int(resp.headers.get("Content-Length", "0"))
        except ValueError:
            content_len = 0
        return tx, ty, ("non_empty" if content_len > MIN_VALID_TILE_BYTES else "empty")
    return tx, ty, "failed"


def _expand_children(
    parents: set[tuple[int, int]],
    grid_x: int,
    grid_y: int,
) -> list[tuple[int, int]]:
    """Expand parent tile coords into valid child coords for tz + 1."""
    children: list[tuple[int, int]] = []
    for px, py in sorted(parents):
        bx, by = px * 2, py * 2
        for dx in (0, 1):
            tx = bx + dx
            if not (0 <= tx < grid_x):
                continue
            for dy in (0, 1):
                ty = by + dy
                if 0 <= ty < grid_y:
                    children.append((tx, ty))
    return children


def run_prefetch(
    map_id: int,
    zooms: list[int] | None,
    workers: int,
    full_grid: bool,
    force: bool,
    dry_run: bool,
    cache_root: Path,
) -> int:
    """Prefetch map tiles and return process exit code (0 on full success)."""
    total_size, version, min_z, max_z = fetch_map_meta(map_id)
    tile_base = TILE_BASE_FMT.format(map_id=map_id, version=version)
    cache_dir = cache_root / str(map_id)

    if zooms is None:
        target_zooms = list(range(min_z, max_z + 1))
    else:
        target_zooms = sorted({max(min_z, min(max_z, z)) for z in zooms})

    print(
        f"Map {map_id}: total_size={total_size}, version={version}, "
        f"zoom_range=[{min_z}..{max_z}]"
    )
    print(f"Cache dir: {cache_dir}")
    print(
        f"Target zooms: {target_zooms} | mode={'full-grid' if full_grid else 'quadtree'} "
        f"| workers={workers} | force={force}"
    )

    if dry_run:
        total_grid = 0
        total_cached = 0
        for tz in target_zooms:
            gx, gy = grid_dimensions(total_size, tz)
            grid_count = gx * gy
            z_dir = cache_dir / str(tz)
            cached_count = (
                sum(1 for f in z_dir.glob(f"*.{TILE_FORMAT}") if _is_cached_valid(f))
                if z_dir.exists()
                else 0
            )
            total_grid += grid_count
            total_cached += cached_count
            print(
                f"  z={tz:2d}: grid={gx}x{gy} ({grid_count:,} slots), "
                f"already_cached={cached_count:,}"
            )
        note = (
            "(quadtree mode will skip empty ocean/border subtrees at runtime)"
            if not full_grid
            else "(full-grid mode will check every slot)"
        )
        print(f"Dry run complete: {total_grid:,} total grid slots, {total_cached:,} cached {note}")
        return 0

    cache_dir.mkdir(parents=True, exist_ok=True)
    started_at = time.monotonic()

    summary: list[dict[str, object]] = []
    total_failed = 0
    total_bytes = 0
    total_downloaded = 0
    total_cached = 0
    total_empty = 0

    if full_grid:
        walk_zooms = target_zooms
    else:
        walk_zooms = list(range(min_z, max(target_zooms) + 1))

    non_empty_prev: set[tuple[int, int]] = set()
    target_set = set(target_zooms)

    with ThreadPoolExecutor(max_workers=max(1, workers)) as executor:
        for tz in walk_zooms:
            gx, gy = grid_dimensions(total_size, tz)
            if full_grid or tz == min_z:
                candidates = [(tx, ty) for tx in range(gx) for ty in range(gy)]
            else:
                candidates = _expand_children(non_empty_prev, gx, gy)

            is_target = tz in target_set
            n_cand = len(candidates)
            non_empty_curr: set[tuple[int, int]] = set()
            cached = downloaded = empty = failed = 0
            bytes_dl = 0
            failed_coords: list[tuple[int, int]] = []
            z_start = time.monotonic()

            if is_target:
                futures = [
                    executor.submit(
                        _process_target_tile, tile_base, cache_dir, tz, tx, ty, force
                    )
                    for tx, ty in candidates
                ]
                done_count = 0
                for fut in as_completed(futures):
                    tx, ty, status, nbytes = fut.result()
                    done_count += 1
                    if status == "cached":
                        cached += 1
                        non_empty_curr.add((tx, ty))
                    elif status == "downloaded":
                        downloaded += 1
                        bytes_dl += nbytes
                        non_empty_curr.add((tx, ty))
                    elif status == "empty":
                        empty += 1
                    else:
                        failed += 1
                        failed_coords.append((tx, ty))
                        # Keep subtree expandable on transient error
                        non_empty_curr.add((tx, ty))

                    if done_count % 200 == 0 or done_count == n_cand:
                        mb = bytes_dl / (1024 * 1024)
                        print(
                            f"  [z={tz:2d}] {done_count}/{n_cand} | "
                            f"dl={downloaded} cached={cached} empty={empty} "
                            f"fail={failed} ({mb:.2f} MB)"
                        )

                z_elapsed = time.monotonic() - z_start
                summary.append({
                    "tz": tz,
                    "candidates": n_cand,
                    "cached": cached,
                    "downloaded": downloaded,
                    "empty": empty,
                    "failed": failed,
                    "bytes": bytes_dl,
                    "elapsed": z_elapsed,
                })
                total_cached += cached
                total_downloaded += downloaded
                total_empty += empty
                total_failed += failed
                total_bytes += bytes_dl
                if failed_coords:
                    sample = failed_coords[:10]
                    print(f"  [WARN] z={tz} failed tiles sample: {sample}")
            else:
                # Ancestor level not in --zooms: probe via cache/HEAD for quadtree pruning
                futures = [
                    executor.submit(_probe_ancestor_tile, tile_base, cache_dir, tz, tx, ty)
                    for tx, ty in candidates
                ]
                for fut in as_completed(futures):
                    tx, ty, status = fut.result()
                    if status == "non_empty":
                        non_empty_curr.add((tx, ty))
                    elif status == "failed":
                        failed += 1
                        non_empty_curr.add((tx, ty))
                total_failed += failed
                print(
                    f"  [probe z={tz:2d}] checked={n_cand}, "
                    f"non_empty={len(non_empty_curr)}, probe_fail={failed}"
                )

            non_empty_prev = non_empty_curr

    total_elapsed = time.monotonic() - started_at
    print("\n=== PREFETCH SUMMARY ===")
    for row in summary:
        mb = int(row["bytes"]) / (1024 * 1024)
        print(
            f"  z={int(row['tz']):2d}: candidates={int(row['candidates']):5d} | "
            f"cached={int(row['cached']):5d} | downloaded={int(row['downloaded']):5d} | "
            f"empty={int(row['empty']):5d} | failed={int(row['failed']):3d} | "
            f"{mb:6.2f} MB | {float(row['elapsed']):5.1f}s"
        )
    print(
        f"TOTAL: cached={total_cached:,}, downloaded={total_downloaded:,}, "
        f"empty={total_empty:,}, failed={total_failed:,}, "
        f"downloaded_size={total_bytes / (1024 * 1024):.2f} MB, "
        f"elapsed={total_elapsed:.1f}s"
    )
    return 0 if total_failed == 0 else 1


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Prefetch Teyvat Interactive Map tiles into test.py's cache."
    )
    parser.add_argument(
        "--map-id",
        type=int,
        default=MAP_ID,
        help=f"Map ID (default: {MAP_ID})",
    )
    parser.add_argument(
        "--zooms",
        type=int,
        nargs="+",
        default=None,
        help="Specific zoom levels to prefetch (default: all from min_zoom to max_zoom)",
    )
    parser.add_argument(
        "--workers",
        type=int,
        default=16,
        help="Number of concurrent download threads (default: 16)",
    )
    parser.add_argument(
        "--full-grid",
        action="store_true",
        help="Disable quadtree pruning and check every (tx, ty) in full grid",
    )
    parser.add_argument(
        "--force",
        action="store_true",
        help="Re-download tiles even if valid cache files already exist",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="Print metadata and grid/cache counts without downloading",
    )
    parser.add_argument(
        "--cache-dir",
        type=Path,
        default=CACHE_ROOT,
        help=f"Root cache directory (default: {CACHE_ROOT})",
    )
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    return run_prefetch(
        map_id=args.map_id,
        zooms=args.zooms,
        workers=args.workers,
        full_grid=args.full_grid,
        force=args.force,
        dry_run=args.dry_run,
        cache_root=args.cache_dir,
    )


if __name__ == "__main__":
    sys.exit(main())
