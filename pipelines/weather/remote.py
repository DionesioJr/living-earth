import http.client
import time
import urllib.error
import urllib.request

ATTEMPTS = 4


class SourceUnavailable(Exception):
    pass


def log(message: str) -> None:
    print(f"[{time.strftime('%H:%M:%S')}] {message}", flush=True)


def fetch(url: str, byte_range: tuple[int, int] | None = None) -> bytes | None:
    headers = {"Range": f"bytes={byte_range[0]}-{byte_range[1]}"} if byte_range else {}
    for attempt in range(1, ATTEMPTS + 1):
        try:
            with urllib.request.urlopen(urllib.request.Request(url, headers=headers), timeout=20) as response:
                body = response.read()
                if byte_range is None or len(body) == byte_range[1] - byte_range[0] + 1:
                    return body
                reason = f"HTTP {response.status}, {len(body)} bytes"
        except urllib.error.HTTPError as error:
            if error.code == 404:
                return None
            reason = str(error)
        except (OSError, http.client.HTTPException) as error:
            reason = str(error)
        log(f"Tentativa {attempt} falhou: {reason}")
        time.sleep(2 * attempt)
    raise SourceUnavailable(f"Não foi possível baixar {url}")
