#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""gdown falso para testes: imita a saída do gdown (tqdm no stderr) sem rede."""
import json
import os
import sys
import time

VERSION = "99.0.0"
FILES = ["foto1.CR2", "sub/pasta/video.mp4", "audio.wav", "doc.pdf", "img_0002.CR2"]


def out(text):
    sys.stderr.write(text + "\n")
    sys.stderr.flush()


def bar(pct, done, total):
    width = 28
    filled = int(width * pct / 100.0)
    sys.stderr.write("\r%3d%%|%s%s| %s/%s [00:0%d<00:05, 12.3MB/s]" % (
        pct, "#" * filled, "-" * (width - filled), done, total, pct % 10))
    sys.stderr.flush()


STEP_DELAY = float(os.environ.get("FAKE_STEP_DELAY", "0.12"))


def main():
    args = sys.argv[1:]
    if "--version" in args:
        print("gdown %s" % VERSION)
        return 0
    empty_listing = any("EMPTYFOLDER" in a for a in args)
    forbidden_folder = any("FORBIDDEN403" in a for a in args)
    if forbidden_folder:
        out(
            "Failed to retrieve folder contents for folder ID: FORBIDDEN403 "
            "(status code 403). You may need to change the permission to "
            "'Anyone with the link', or have had many accesses."
        )
        return 1
    if os.environ.get("FAKE_COOKIE_FAIL") == "1" and "--cookies-from-browser" in args:
        # simula o macOS bloqueando a pasta do navegador (sem Acesso Total ao Disco)
        browser = args[args.index("--cookies-from-browser") + 1]
        out("Failed to import cookies from %s into /tmp/cookies.txt:" % browser)
        out('\tcould not find %s cookies database in "/Users/x/Library/Application Support/%s"' % (browser, browser))
        return 1
    if "--json" in args:
        print(json.dumps([] if empty_listing
                         else [{"url": "https://example/1", "path": p} for p in FILES]))
        return 0
    if empty_listing:
        # simula o Drive devolvendo listagem vazia ("muitos acessos")
        out("Retrieving folder contents")
        out("Retrieving folder contents completed")
        out("Building directory structure")
        out("Building directory structure completed")
        out("Download completed")
        return 0

    output = None
    for i, a in enumerate(args):
        if a in ("-O", "--output") and i + 1 < len(args):
            output = args[i + 1]
    url = next((a for a in args if a.startswith("http") or len(a) > 20), "")
    output = output or "./"
    if not output.endswith("/"):
        output += "/"
    root = os.path.join(output, "Pasta de Teste")
    os.makedirs(root, exist_ok=True)

    skip = "--continue" in args and os.environ.get("FAKE_SKIP_ALL") == "1"
    out("Retrieving folder contents")
    out("Retrieving folder contents completed")
    out("Building directory structure")
    out("Building directory structure completed")

    for idx, name in enumerate(FILES):
        path = os.path.join(root, name)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        if skip or os.path.exists(path):
            out("Skipping already downloaded file %s" % path)
            continue
        out("Processing file id%d %s" % (idx, os.path.basename(name)))
        out("Downloading...")
        out("From: https://drive.google.com/uc?id=id%d" % idx)
        out("To: %s" % path)
        total = "10.0MB"
        for pct in range(0, 101, 10):
            bar(pct, "%.1fMB" % (pct / 10.0), total)
            time.sleep(STEP_DELAY)
        sys.stderr.write("\n")
        sys.stderr.flush()
        with open(path, "wb") as fh:
            fh.write(b"x" * 1024)
    out("Download completed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
