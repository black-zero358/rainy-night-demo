"""Get the exact source files for re-authoring. The player runs entirely offline."""

import argparse
import hashlib
import json
import os
from pathlib import Path
from tempfile import NamedTemporaryFile
from urllib.request import Request, urlopen

MANIFEST = Path(__file__).with_name("sources.json")
DEFAULT = MANIFEST.parents[2] / ".work" / "sources"
USER_AGENT = "RainyNightDemo/2.0 (github.com/black-zero358/rainy-night-demo)"


def verify(path, spec):
    if path.stat().st_size != spec["size"]:
        raise ValueError(f"Unexpected size for {path.name}")
    with path.open("rb") as stream:
        checksum = hashlib.file_digest(stream, "sha256").hexdigest()
    if checksum != spec["sha256"]:
        raise ValueError(f"SHA-256 mismatch for {path.name}")


def get(path, spec):
    headers = {"User-Agent": USER_AGENT}
    if spec.get("prefix"):
        headers["Range"] = f"bytes=0-{spec['prefix'] - 1}"
    urls = [spec["url"]]
    if "mirror" in spec:
        urls.append(spec["mirror"])
    path.parent.mkdir(exist_ok=True, parents=True)
    for url in urls:
        with NamedTemporaryFile(dir=path.parent, delete=False) as output:
            temp = Path(output.name)
        try:
            request = Request(url, headers=headers)
            with urlopen(request, timeout=90) as response, temp.open("wb") as dest:
                remaining = spec["size"]
                while remaining > 0:
                    data = response.read(min(remaining, 1024 * 512))
                    if not data:
                        break
                    dest.write(data)
                    remaining -= len(data)
            verify(temp, spec)
            # Link a verified file without overwriting a concurrent download.
            os.link(temp, path)
            return
        except (OSError, ValueError) as exc:
            if url == urls[-1]:
                raise
            print(f"{exc}. Trying the pinned mirror.")
        finally:
            temp.unlink(missing_ok=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--verify-only",
        action="store_true",
        help="check the cache with no network access",
    )
    args = parser.parse_args()
    files = json.loads(MANIFEST.read_text("utf8"))
    for name, info in files.items():
        path = (DEFAULT / name).resolve()
        if not path.is_relative_to(DEFAULT.resolve()):
            raise ValueError(name)
        if not args.verify_only and not path.exists():
            print("Downloading", name, flush=True)
            get(path, info)
        verify(path, info)
    print(f"Verified {len(files)} source files")


if __name__ == "__main__":
    main()
