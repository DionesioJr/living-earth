# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import threading
import time
import unicodedata
import urllib.request
from concurrent.futures import FIRST_COMPLETED, ThreadPoolExecutor, wait
from pathlib import Path

from city_registry import DATA, PIPELINES, REFERENCE, inland_cities, read_cities, save_city
from new_city_steps import SKIPPED, Step, steps_of

SMALLEST_FREE_BYTES = 2 * 1024**3
WORKERS = 3
LARGEST_REPEATS = 12
BOUNDS_MARGIN = 0.01
PERNAMBUCO = "26"
IBGE_FILES = ("ibge_municipalities.json", "ibge_boundaries.geojson")
LOCK = threading.Lock()
OVERPASS_SERVERS = (
    "https://overpass-api.de/api/interpreter",
    "https://overpass.private.coffee/api/interpreter",
    "https://maps.mail.ru/osm/tools/overpass/api/interpreter",
)
PROBE = "?data=%5Bout%3Ajson%5D%3Bnode%281%29%3Bout%3B"


def overpass_server() -> str:
    for server in OVERPASS_SERVERS:
        request = urllib.request.Request(server + PROBE, headers={"User-Agent": "earth-new-city-pipeline/1.0"})
        try:
            with urllib.request.urlopen(request, timeout=30) as response:
                json.load(response)
            return server
        except (OSError, ValueError) as problem:
            say(f"{server} indisponível: {problem}")
    say("nenhum servidor Overpass respondeu agora; as etapas que baixarem do OpenStreetMap podem falhar")
    return OVERPASS_SERVERS[1]


def folder_name(name: str) -> str:
    plain = unicodedata.normalize("NFKD", name).encode("ascii", "ignore").decode().lower()
    return re.sub(r"[^a-z0-9]+", "_", plain).strip("_")


def ibge_folder() -> Path:
    folder = DATA / "source/places/search"
    folder.mkdir(parents=True, exist_ok=True)
    for file in IBGE_FILES:
        if not (folder / file).exists():
            shutil.copyfile(REFERENCE / "source/places/search" / file, folder / file)
    return folder


def municipality(name: str) -> tuple[str, list[float]]:
    folder = ibge_folder()
    towns = json.loads((folder / IBGE_FILES[0]).read_text(encoding="utf-8"))
    found = [town for town in towns
             if folder_name(town["nome"]) == folder_name(name) and str(town["id"]).startswith(PERNAMBUCO)]
    if not found:
        raise SystemExit(f"Município de Pernambuco não encontrado: {name}")
    features = json.loads((folder / IBGE_FILES[1]).read_text(encoding="utf-8"))["features"]
    geometry = next(f["geometry"] for f in features if f["properties"]["codarea"] == str(found[0]["id"]))
    points = list(flattened(geometry["coordinates"]))
    longitudes, latitudes = [p[0] for p in points], [p[1] for p in points]
    bounds = [min(longitudes) - BOUNDS_MARGIN, min(latitudes) - BOUNDS_MARGIN,
              max(longitudes) + BOUNDS_MARGIN, max(latitudes) + BOUNDS_MARGIN]
    return found[0]["nome"], [round(value, 3) for value in bounds]


def flattened(nested: list):
    if isinstance(nested[0], (int, float)):
        yield nested
        return
    for item in nested:
        yield from flattened(item)


def overlapping(name: str, bounds: list[float]) -> list[str]:
    west, south, east, north = bounds
    return [other for other, city in read_cities().items() if other != name
            and city["bounds"][0] < east and west < city["bounds"][2]
            and city["bounds"][1] < north and south < city["bounds"][3]]


def register(options: argparse.Namespace) -> str:
    title, bounds = municipality(options.name) if not options.bounds else (options.name, options.bounds)
    name = folder_name(options.name)
    known = read_cities().get(name, {})
    city = known | {"bounds": options.bounds or known.get("bounds") or bounds, "inland": True, "title": title}
    if options.centre:
        city["centre"] = options.centre
    if options.detail:
        city["detail"] = options.detail
    if clash := overlapping(name, city["bounds"]):
        raise SystemExit(f"Os limites cruzam {', '.join(clash)}: prédios apareceriam duas vezes. Use --bounds.")
    save_city(name, city)
    return name


class Run:
    def __init__(self, city: str):
        self.city = city
        self.folder = DATA / "source/new_city" / city
        self.folder.mkdir(parents=True, exist_ok=True)

    def marker(self, step: Step) -> Path:
        return self.folder / f"{step.id}.done"

    def execute(self, step: Step) -> str:
        log = self.folder / f"{step.id}.log"
        started = time.monotonic()
        script, *arguments = step.command
        command = ["uv", "run", "--no-project", str(PIPELINES / script), *arguments]
        environment = os.environ | {"PYTHONUNBUFFERED": "1", "EARTH_REFERENCE_DATA": str(REFERENCE)}
        for _ in range(LARGEST_REPEATS):
            if shutil.disk_usage(DATA).free < SMALLEST_FREE_BYTES:
                return "menos de 2 GB livres no disco"
            done = subprocess.run(command, capture_output=True, text=True, cwd=PIPELINES, env=environment)
            output = done.stdout + done.stderr
            with log.open("a", encoding="utf-8") as target:
                target.write(output)
            again = step.repeat_while and re.search(step.repeat_while, output)
            if not again:
                break
        if done.returncode or again:
            lines = [line for line in output.strip().splitlines() if line.strip()]
            return lines[-1][-300:] if lines else f"código {done.returncode}"
        self.marker(step).write_text(f"{time.monotonic() - started:.0f}\n")
        return ""


def say(text: str) -> None:
    with LOCK:
        print(f"{time.strftime('%H:%M:%S')} {text}", flush=True)


def finished_steps(run: Run, steps: list[Step]) -> set[str]:
    done: set[str] = set()
    while True:
        fresh = {step.id for step in steps if step.id not in done and run.marker(step).exists()
                 and all(needed in done for needed in step.after)}
        if not fresh:
            return done
        done |= fresh


def run_all(run: Run, steps: list[Step], workers: int) -> dict[str, str]:
    done = finished_steps(run, steps)
    failed: dict[str, str] = {}
    running = {}
    with ThreadPoolExecutor(workers) as pool:
        while True:
            started = {step.id for step in running.values()}
            for step in steps:
                if len(running) >= workers or step.id in done or step.id in failed or step.id in started:
                    continue
                if broken := [needed for needed in step.after if needed in failed]:
                    failed[step.id] = f"depende de {broken[0]}"
                elif all(needed in done for needed in step.after):
                    say(f"{run.city}: {step.id}")
                    running[pool.submit(run.execute, step)] = step
                    started.add(step.id)
            if not running:
                return failed
            finished, _ = wait(running, return_when=FIRST_COMPLETED)
            for job in finished:
                step = running.pop(job)
                if problem := job.result():
                    failed[step.id] = problem
                    say(f"{run.city}: {step.id} FALHOU: {problem}")
                else:
                    done.add(step.id)


def size_of(folder: Path) -> float:
    return sum(path.stat().st_size for path in folder.rglob("*") if path.is_file()) / 1e6


def share_terrain(city: str) -> None:
    own = DATA / "regions" / city / "terrain"
    for other in (name for name in inland_cities() if name != city):
        theirs = DATA / "regions" / other / "terrain"
        shared = [path for path in own.glob("*/*/*.bin") if (theirs / path.relative_to(own)).exists()]
        for path in shared:
            shutil.copyfile(path, theirs / path.relative_to(own))
        if shared:
            say(f"{city}: relevo compartilhado copiado para {other}, {len(shared)} blocos")


def report(run: Run, steps: list[Step], failed: dict[str, str], seconds: float) -> None:
    region = DATA / "regions" / run.city
    region.mkdir(parents=True, exist_ok=True)
    lines = [f"\nRelatório de {run.city} ({seconds / 60:.1f} min nesta execução)", "Feito:"]
    for folder in sorted(path for path in region.iterdir() if path.is_dir()):
        lines.append(f"  {folder.name}: {size_of(folder):.1f} MB")
    lines.append(f"  total publicado: {size_of(region):.1f} MB")
    spent = sum(float(run.marker(step).read_text()) for step in steps if run.marker(step).exists())
    lines.append(f"  soma do tempo das etapas: {spent / 60:.1f} min")
    lines.append("Não se aplica:")
    lines += [f"  {what}: {why}" for what, why in SKIPPED.items()]
    lines.append("Faltou:" if failed else "Faltou: nenhuma etapa falhou.")
    lines += [f"  {step}: {why}" for step, why in failed.items()]
    check = subprocess.run([sys.executable, str(PIPELINES / "check_city.py"), run.city],
                           capture_output=True, text=True)
    text = "\n".join(lines) + "\n" + check.stdout + check.stderr
    print(text, flush=True)
    (run.folder / "report.txt").write_text(text, encoding="utf-8")


def main() -> None:
    parser = argparse.ArgumentParser(description="Gera todos os assuntos de uma cidade do interior.")
    parser.add_argument("name", help="nome do município de Pernambuco, ou da região com --bounds")
    parser.add_argument("--bounds", type=float, nargs=4, metavar=("O", "S", "L", "N"))
    parser.add_argument("--centre", type=float, nargs=2, metavar=("LON", "LAT"))
    parser.add_argument("--detail", type=float, nargs=4, metavar=("O", "S", "L", "N"), help="área do centro em detalhe")
    parser.add_argument("--only", nargs="*", help="só estas etapas (prefixos), e as que elas exigem")
    parser.add_argument("--redo", nargs="*", default=[], help="refaz as etapas com estes prefixos")
    parser.add_argument("--workers", type=int, default=WORKERS)
    options = parser.parse_args()
    ibge_folder()
    started = time.monotonic()
    city = register(options)
    os.environ.setdefault("EARTH_OVERPASS", overpass_server())
    run, steps = Run(city), steps_of(city)
    for step in steps:
        if any(step.id.startswith(prefix) for prefix in options.redo):
            run.marker(step).unlink(missing_ok=True)
    wanted = steps
    if options.only:
        chosen = {step.id for step in steps if any(step.id.startswith(prefix) for prefix in options.only)}
        for step in reversed(steps):
            if step.id in chosen:
                chosen |= set(step.after)
        wanted = [step for step in steps if step.id in chosen]
    rebuilds_relief = not run.marker(steps[1]).exists()
    failed = run_all(run, wanted, options.workers)
    if rebuilds_relief and run.marker(steps[1]).exists():
        share_terrain(city)
    report(run, steps, failed, time.monotonic() - started)
    raise SystemExit(bool(failed))


if __name__ == "__main__":
    main()
