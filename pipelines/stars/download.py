# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
import hashlib
import urllib.request

from sources import CATALOG, CATALOG_SHA256, CATALOG_URL

CLIENT = "earth-stars-pipeline/1.0"


def main() -> None:
    if CATALOG.is_file() and hashlib.sha256(CATALOG.read_bytes()).hexdigest() == CATALOG_SHA256:
        print(f"Catálogo já baixado: {CATALOG}")
        return
    request = urllib.request.Request(CATALOG_URL, headers={"User-Agent": CLIENT})
    with urllib.request.urlopen(request, timeout=120) as response:
        content = response.read()
    found = hashlib.sha256(content).hexdigest()
    if found != CATALOG_SHA256:
        raise SystemExit(f"Catálogo incompleto ou alterado: {len(content)} bytes, SHA-256 {found}")
    CATALOG.parent.mkdir(parents=True, exist_ok=True)
    partial = CATALOG.with_suffix(".partial")
    partial.write_bytes(content)
    partial.replace(CATALOG)
    print(f"Catálogo salvo: {CATALOG}, {len(content)} bytes")


if __name__ == "__main__":
    main()
