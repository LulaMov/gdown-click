# Privacy Policy — gdown-click

_Last updated: 2026-12-08_

gdown-click is a local macOS application and an optional Chromium extension. This policy
explains what the extension accesses and where the data goes.

## What the extension accesses

When you click the gdown-click toolbar button or the **Download with gdown** context-menu
item on a Google Drive page, the extension reads:

- the current Drive page URL and title;
- the Google Drive session cookies that the browser already stores for
  `google.com`, `drive.google.com`, `docs.google.com` and `googleusercontent.com`.

The extension does not read browsing history, page content, passwords, or cookies from other
sites.

## Where the data goes

The URL, title and cookies are sent through Chrome's native messaging API to the local native
host `com.lulamov.gdownhost`, which runs on the same Mac and passes the request to the
gdown-click app. The app uses the cookies only to download the folder or file you requested.

Data is **not** sent to a remote server operated by gdown-click, and the extension has no
analytics, tracking, advertising or telemetry. There is no account, and no data is sold or
shared with third parties.

## Storage and retention

The extension itself does not persist the URL or cookies. The gdown-click app may store a
job's cookies temporarily in `~/.config/gdown-click/cookies/` with file mode `600`; they are
deleted when the job is removed. Download logs are stored in
`~/.config/gdown-click/logs/`. Users can remove jobs, delete these folders, or uninstall the
app at any time.

## Your choices

- Do not install the extension if you do not want it to read Drive cookies; you can use the
  app's **Private folder** option with saved cookies instead.
- Remove the extension at any time from `brave://extensions` / `chrome://extensions`.
- Remove the native host and app with the project's uninstall instructions.
- Revoke Full Disk Access for the app in macOS System Settings if you granted it.

## Contact

For privacy questions, open an issue in the project's GitHub repository or contact the
project maintainers through the repository.
