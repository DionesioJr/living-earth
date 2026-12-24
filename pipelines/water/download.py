# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
import shutil
import urllib.request
import zipfile

from paths import TYPE_IDENTIFIER, WORK

URL = (
    "https://dap.ceda.ac.uk/bodc/gebco/global/gebco_2026/"
    "type_identifier_grid/geotiff/gebco_2026_tid_geotiff.zip?download=1"
)


def main() -> None:
    WORK.mkdir(parents=True, exist_ok=True)
    if not TYPE_IDENTIFIER.exists():
        partial = TYPE_IDENTIFIER.with_name(TYPE_IDENTIFIER.name + ".tmp")
        with urllib.request.urlopen(URL, timeout=60) as response, partial.open("wb") as file:
            shutil.copyfileobj(response, file, 1024 * 1024)
            if file.tell() != int(response.headers["Content-Length"]):
                raise SystemExit("Download incompleto. Rode de novo.")
        partial.replace(TYPE_IDENTIFIER)
    with zipfile.ZipFile(TYPE_IDENTIFIER) as contents:
        broken = contents.testzip()
    if broken:
        raise SystemExit(f"Arquivo corrompido dentro do zip: {broken}")
    print(f"Download íntegro: {TYPE_IDENTIFIER}", flush=True)


if __name__ == "__main__":
    main()
