use crate::config::atomic_write;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Runtime Python `sitecustomize.py` injected via `PYTHONPATH` when spawning `gdown`.
///
/// Why this exists:
/// 1. `gdown` ignores Google multi-account sessions (`/u/<N>/` or `?authuser=<N>`), always
///    hitting `https://drive.google.com/embeddedfolderview?id=<id>` and `uc?id=<id>` as the
///    primary session (`u/0`), which returns `HTTP 403` whenever a private folder/file is shared
///    with a secondary logged-in account (e.g. `u/5`).
/// 2. Google Drive often responds to `embeddedfolderview` with an HTML `<meta http-equiv="refresh">`
///    handoff (`<title>Redirecting...</title>`), which `requests` does not follow automatically,
///    causing `gdown` to treat the folder as empty (`0` files).
///
/// The hook uses `sys.meta_path` so non-`gdown` scripts (like `fake_gdown.py` in tests) pay zero
/// import overhead and run untouched.
pub const SITECUSTOMIZE_PY: &str = r#"from __future__ import annotations

import contextvars
import importlib.abc
import importlib.machinery
import re
import sys
import urllib.parse

_ACTIVE_AUTHUSER: contextvars.ContextVar[int | None] = contextvars.ContextVar(
    "gdown_click_authuser", default=None
)
_PATCHED_MODULES: set[str] = set()

_META_REFRESH_RE = re.compile(r"url=([^\"'>\s]+)", re.IGNORECASE)
_PATH_AUTHUSER_RE = re.compile(r"/(?:u|b)/(\d+)(?:/|$)")


def _extract_authuser_from_url(url: str | None) -> int | None:
    if not url:
        return None
    try:
        parsed = urllib.parse.urlsplit(url)
    except Exception:
        return None
    qs = urllib.parse.parse_qs(parsed.query)
    if "authuser" in qs and qs["authuser"]:
        val = qs["authuser"][0].strip()
        if val.isdigit():
            return int(val)
    m = _PATH_AUTHUSER_RE.search(parsed.path or "")
    if m:
        return int(m.group(1))
    return None


def _extract_cli_authuser() -> int | None:
    for arg in sys.argv[1:]:
        if arg.startswith("http://") or arg.startswith("https://"):
            au = _extract_authuser_from_url(arg)
            if au is not None:
                return au
    return None


def _extract_cli_resourcekey() -> str | None:
    for arg in sys.argv[1:]:
        if arg.startswith("http://") or arg.startswith("https://"):
            try:
                qs = urllib.parse.parse_qs(urllib.parse.urlsplit(arg).query)
                if "resourcekey" in qs and qs["resourcekey"]:
                    rk = qs["resourcekey"][0].strip()
                    if rk:
                        return rk
            except Exception:
                continue
    return None


def _add_authuser_param(url: str, authuser: int | None) -> str:
    if authuser is None or not url:
        return url
    try:
        parts = urllib.parse.urlsplit(url)
    except Exception:
        return url
    host = (parts.hostname or "").lower()
    if host not in ("drive.google.com", "docs.google.com"):
        return url
    if _PATH_AUTHUSER_RE.search(parts.path or ""):
        return url
    qs = urllib.parse.parse_qsl(parts.query, keep_blank_values=True)
    if any(k.lower() == "authuser" for k, _ in qs):
        return url
    qs.append(("authuser", str(authuser)))
    new_query = urllib.parse.urlencode(qs)
    return urllib.parse.urlunsplit(parts._replace(query=new_query))


def _is_google_host(url: str) -> bool:
    try:
        host = (urllib.parse.urlsplit(url).hostname or "").lower()
    except Exception:
        return False
    return host == "google.com" or host.endswith(".google.com")


def _follow_meta_refresh(sess, res, verify, timeout, max_hops: int = 5):
    import bs4

    cur = res
    visited = {cur.url}
    for _ in range(max_hops):
        if cur.status_code != 200:
            break
        ct = cur.headers.get("Content-Type", "")
        if "html" not in ct.lower():
            break
        soup = bs4.BeautifulSoup(cur.text, features="html.parser")
        meta = soup.find(
            "meta", attrs={"http-equiv": re.compile(r"^refresh$", re.IGNORECASE)}
        )
        if not meta or not meta.get("content"):
            break
        m = _META_REFRESH_RE.search(str(meta.get("content", "")))
        if not m:
            break
        raw_target = m.group(1).replace("&amp;", "&").strip("'\"")
        next_url = urllib.parse.urljoin(cur.url, raw_target)
        if next_url in visited or not _is_google_host(next_url):
            break
        visited.add(next_url)
        cur = sess.get(next_url, verify=verify, timeout=timeout)
    return cur


def _is_signin_or_redirect_trap(res) -> bool:
    try:
        host = (urllib.parse.urlsplit(res.url).hostname or "").lower()
    except Exception:
        host = ""
    if host == "accounts.google.com":
        return True
    if res.status_code != 200:
        return False
    import bs4

    soup = bs4.BeautifulSoup(res.text, features="html.parser")
    title = (
        soup.title.string.strip() if (soup.title and soup.title.string) else ""
    ).lower()
    return title in ("redirecting...", "google drive: sign-in", "google drive: login")


def _patch_download_module(mod) -> None:
    if "gdown.download" in _PATCHED_MODULES:
        return
    _PATCHED_MODULES.add("gdown.download")

    orig_download = mod.download
    orig_get_download_response = mod._get_download_response
    FileURLRetrievalError = mod.FileURLRetrievalError

    def patched_get_download_response(
        *,
        sess,
        responses,
        url,
        gdrive_file_id,
        format,
        verify,
        timeout,
        retry,
        use_cookies,
        cookies_file,
    ):
        au = _ACTIVE_AUTHUSER.get()
        if au is None:
            au = _extract_authuser_from_url(url)
        if au is None:
            au = _extract_cli_authuser()

        def _call_with_au(candidate_au: int | None):
            orig_sess_get = sess.get

            def _wrapped_get(req_url, *args, **kwargs):
                return orig_sess_get(
                    _add_authuser_param(req_url, candidate_au), *args, **kwargs
                )

            sess.get = _wrapped_get
            try:
                return orig_get_download_response(
                    sess=sess,
                    responses=responses,
                    url=_add_authuser_param(url, candidate_au),
                    gdrive_file_id=gdrive_file_id,
                    format=format,
                    verify=verify,
                    timeout=timeout,
                    retry=retry,
                    use_cookies=use_cookies,
                    cookies_file=cookies_file,
                )
            finally:
                sess.get = orig_sess_get

        try:
            res, final_url = _call_with_au(au)
            if au is not None:
                _ACTIVE_AUTHUSER.set(au)
            return res, final_url
        except FileURLRetrievalError:
            if not (use_cookies and gdrive_file_id and len(sess.cookies) > 0):
                raise
            tried = {au}
            for cand in range(8):
                if cand in tried:
                    continue
                tried.add(cand)
                try:
                    res, final_url = _call_with_au(cand)
                    _ACTIVE_AUTHUSER.set(cand)
                    return res, final_url
                except FileURLRetrievalError:
                    continue
            raise

    def patched_download(*args, **kwargs):
        url_arg = kwargs.get("url") if "url" in kwargs else (args[0] if args else None)
        au_from_url = _extract_authuser_from_url(url_arg)
        token = None
        if au_from_url is not None and _ACTIVE_AUTHUSER.get() is None:
            token = _ACTIVE_AUTHUSER.set(au_from_url)
        try:
            return orig_download(*args, **kwargs)
        finally:
            if token is not None:
                _ACTIVE_AUTHUSER.reset(token)

    mod._get_download_response = patched_get_download_response
    mod.download = patched_download
    if "gdown" in sys.modules:
        setattr(sys.modules["gdown"], "download", patched_download)


def _patch_download_folder_module(mod) -> None:
    if "gdown.download_folder" in _PATCHED_MODULES:
        return
    _PATCHED_MODULES.add("gdown.download_folder")

    from http import HTTPStatus
    import bs4

    orig_download_folder = mod.download_folder
    DownloadError = mod.DownloadError
    _parse_google_drive_folder_id = mod._parse_google_drive_folder_id
    _GoogleDriveFile = mod._GoogleDriveFile

    if "gdown.download" in sys.modules:
        _patch_download_module(sys.modules["gdown.download"])
        mod.download = sys.modules["gdown.download"].download

    def _fetch_embedded(sess, folder_id: str, verify, timeout, authuser: int | None):
        q: dict[str, str] = {"id": folder_id}
        rk = _extract_cli_resourcekey()
        if rk:
            q["resourcekey"] = rk
        params = urllib.parse.urlencode(q)
        if authuser is not None:
            url = f"https://drive.google.com/u/{authuser}/embeddedfolderview?{params}"
        else:
            url = f"https://drive.google.com/embeddedfolderview?{params}"
        res = sess.get(url, verify=verify, timeout=timeout)
        return _follow_meta_refresh(sess, res, verify, timeout)

    def patched_parse_embedded_folder_view(*, sess, folder_id, verify, timeout):
        au = _ACTIVE_AUTHUSER.get()
        if au is None:
            au = _extract_cli_authuser()

        res = _fetch_embedded(sess, folder_id, verify, timeout, au)
        ok = res.status_code == HTTPStatus.OK and not _is_signin_or_redirect_trap(res)

        if not ok and len(sess.cookies) > 0:
            first_res = res
            tried = {au}
            for cand in [None, 0, 1, 2, 3, 4, 5, 6, 7]:
                if cand in tried:
                    continue
                tried.add(cand)
                cand_res = _fetch_embedded(sess, folder_id, verify, timeout, cand)
                if (
                    cand_res.status_code == HTTPStatus.OK
                    and not _is_signin_or_redirect_trap(cand_res)
                ):
                    res = cand_res
                    _ACTIVE_AUTHUSER.set(cand)
                    ok = True
                    break
            if not ok:
                res = first_res
        elif ok and au is not None:
            _ACTIVE_AUTHUSER.set(au)

        if res.status_code != HTTPStatus.OK:
            raise DownloadError(
                f"Failed to retrieve folder contents for folder ID: {folder_id} "
                f"(status code {res.status_code}). "
                "You may need to change the permission to "
                "'Anyone with the link', or have had many accesses. "
                "Check FAQ in https://github.com/wkentaro/gdown?tab=readme-ov-file#faq.",
            )

        if _is_signin_or_redirect_trap(res):
            raise DownloadError(
                f"Failed to retrieve folder contents for folder ID: {folder_id} "
                "(status code 403). Google Drive redirected to the sign-in page "
                "(cookies expired or account does not have access).",
            )

        soup = bs4.BeautifulSoup(res.text, features="html.parser")
        if soup.title is None or soup.title.string is None:
            raise DownloadError(
                f"Failed to parse folder contents for folder ID: {folder_id}. "
                "The page structure may have changed.",
            )
        folder_name = soup.title.string

        children: list[tuple[str, str, str]] = []
        for a_tag in soup.find_all(name="a"):
            href = a_tag.get("href", "")
            if not isinstance(href, str):
                continue

            file_match = re.match(
                pattern=r"https://drive\.google\.com/file/(?:u/\d+/)?d/([-\w]{25,})/view",
                string=href,
            )
            if file_match:
                children.append(
                    (
                        file_match.group(1),
                        a_tag.get_text(strip=True),
                        "application/octet-stream",
                    )
                )
                continue

            docs_match = re.match(
                pattern=r"https://docs\.google\.com/(\w+)/(?:u/\d+/)?d/([-\w]{25,})/",
                string=href,
            )
            if docs_match:
                kind, file_id = docs_match.groups()
                file_type = "application/vnd.google-apps." + kind.removesuffix("s")
                children.append((file_id, a_tag.get_text(strip=True), file_type))
                continue

            child_folder_id = _parse_google_drive_folder_id(url=href)
            if child_folder_id is None:
                m_sub = re.match(
                    r"https://drive\.google\.com/drive/(?:u/\d+/)?folders/([-\w]{25,})",
                    href,
                )
                if m_sub:
                    child_folder_id = m_sub.group(1)
            if child_folder_id is not None:
                children.append(
                    (
                        child_folder_id,
                        a_tag.get_text(strip=True),
                        _GoogleDriveFile.TYPE_FOLDER,
                    )
                )
                continue

        return (folder_name, children)

    def patched_download_folder(*args, **kwargs):
        url_arg = kwargs.get("url") if "url" in kwargs else (args[0] if args else None)
        au = _extract_authuser_from_url(url_arg)
        if au is None:
            au = _extract_cli_authuser()
        token = _ACTIVE_AUTHUSER.set(au)
        try:
            return orig_download_folder(*args, **kwargs)
        finally:
            _ACTIVE_AUTHUSER.reset(token)

    mod._parse_embedded_folder_view = patched_parse_embedded_folder_view
    mod.download_folder = patched_download_folder
    if "gdown" in sys.modules:
        setattr(sys.modules["gdown"], "download_folder", patched_download_folder)
    if "gdown.__main__" in sys.modules:
        setattr(
            sys.modules["gdown.__main__"], "download_folder", patched_download_folder
        )


class _GdownPatchFinder(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path, target=None):
        if fullname not in ("gdown.download", "gdown.download_folder", "gdown.__main__"):
            return None
        try:
            idx = sys.meta_path.index(self)
        except ValueError:
            return None
        finder = sys.meta_path.pop(idx)
        try:
            spec = importlib.machinery.PathFinder.find_spec(fullname, path)
            if spec is None or spec.loader is None:
                for f in sys.meta_path:
                    if hasattr(f, "find_spec"):
                        spec = f.find_spec(fullname, path, target)
                        if spec is not None:
                            break
        finally:
            sys.meta_path.insert(idx, finder)

        if spec is None or spec.loader is None:
            return None

        orig_loader = spec.loader

        class _PatchingLoader(importlib.abc.Loader):
            def create_module(self, s):
                if hasattr(orig_loader, "create_module"):
                    return orig_loader.create_module(s)
                return None

            def exec_module(self, module):
                orig_loader.exec_module(module)
                if fullname == "gdown.download":
                    _patch_download_module(module)
                elif fullname == "gdown.download_folder":
                    _patch_download_folder_module(module)
                elif fullname == "gdown.__main__":
                    if "gdown.download" in sys.modules:
                        _patch_download_module(sys.modules["gdown.download"])
                        module.download = sys.modules["gdown.download"].download
                    if "gdown.download_folder" in sys.modules:
                        _patch_download_folder_module(
                            sys.modules["gdown.download_folder"]
                        )
                        module.download_folder = sys.modules[
                            "gdown.download_folder"
                        ].download_folder

        spec.loader = _PatchingLoader()
        return spec


sys.meta_path.insert(0, _GdownPatchFinder())
"#;

pub fn ensure_pyshim(base_dir: &Path) -> io::Result<PathBuf> {
    let dir = base_dir.join("pyshim");
    fs::create_dir_all(&dir)?;
    let target = dir.join("sitecustomize.py");
    let up_to_date = fs::read_to_string(&target)
        .map(|cur| cur == SITECUSTOMIZE_PY)
        .unwrap_or(false);
    if !up_to_date {
        atomic_write(&target, SITECUSTOMIZE_PY, None)?;
    }
    Ok(dir)
}

/// Install `sitecustomize.py` into a `gdown-click` venv's `site-packages` (best-effort)
/// so direct CLI invocations of `~/.local/share/gdown-click/venv/bin/gdown` also benefit.
pub fn install_into_venv(venv_dir: &Path) {
    let lib_dir = venv_dir.join("lib");
    let Ok(entries) = fs::read_dir(&lib_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with("python") {
            let sp = entry.path().join("site-packages");
            if sp.is_dir() {
                let target = sp.join("sitecustomize.py");
                let up_to_date = fs::read_to_string(&target)
                    .map(|cur| cur == SITECUSTOMIZE_PY)
                    .unwrap_or(false);
                if !up_to_date {
                    let _ = atomic_write(&target, SITECUSTOMIZE_PY, None);
                }
            }
        }
    }
}

pub fn prepend_pythonpath(shim_dir: &Path) -> OsString {
    let mut paths = vec![shim_dir.to_path_buf()];
    if let Some(existing) = std::env::var_os("PYTHONPATH") {
        for p in std::env::split_paths(&existing) {
            if p != shim_dir {
                paths.push(p);
            }
        }
    }
    std::env::join_paths(paths).unwrap_or_else(|_| shim_dir.as_os_str().to_owned())
}
