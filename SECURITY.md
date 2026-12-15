# Security

## Reporting a vulnerability

Please email **rithvikv05@gmail.com** with a description of the problem, the
steps to reproduce it, and the StatSEM version and operating system. Do not
open a public issue for security problems. You will receive an acknowledgement
within five working days. Please allow time for a fix before disclosing the
issue publicly.

## Security model

StatSEM is a local desktop application. Your studies and data stay on your
computer; the app sends nothing to a server. Links you click (the website,
feedback email) open in your system browser.

**Local engine.** The statistical engine runs as a separate process that
listens only on the loopback address (`127.0.0.1`) on a random port. Each launch
creates a random 256-bit session token that is passed to the app over a private
pipe. Every request must carry it, so other programs and web pages cannot use the
engine. The engine also checks the `Host` and `Origin` headers, limits the
number of connections and request sizes, and exits when the app closes or crashes.

**App window.** The interface runs under a strict content security policy: no
remote or inline scripts, and network access only to the local engine. Fonts and
icons are bundled. The window can write files only where you choose in a save
dialog.

**Files you open.** Study files, archives and data files may come from other
people, so each one is treated as untrusted:

- Study files (`.stsm`) are checked before import: SQLite signature, integrity
  check, only StatSEM tables, and no triggers or views. SQL in a file's schema is
  never trusted.
- Study and workspace archives (`.zip`) are extracted only for known file names,
  with limits on size, file count and compression ratio. Entries cannot write
  outside their destination.
- Workspace files can refer only to studies inside their own folder.
- CSV, Excel and SPSS files are parsed by the engine with limits on size and
  cell count. The importers are fuzz-tested.
- CSV exports guard against spreadsheet formula injection.

**Dependencies.** Rust dependencies are checked with `cargo deny` (security
advisories, licenses, sources) and npm dependencies with `npm audit`. See
`docs/THIRD_PARTY_LICENSES.md`.

## Beta limitations

- Beta installers are not yet code-signed. Windows SmartScreen and macOS
  Gatekeeper will show a warning the first time you open StatSEM.
- Licensing and online activation are not part of the beta.
