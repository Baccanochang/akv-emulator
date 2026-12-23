<!-- Modified by AKV Studio for the Rust and Tauri edition. -->
# Security policy

AKV Studio is a local development emulator. Use synthetic test data on a trusted machine. The service issues a public development token and does not enforce Azure identity or role assignments. Keep it on loopback. The database, key files, exports and offline copies may contain plaintext secrets or private keys.

Prefer trusting the instance certificate in a single test client. If you added it to the Windows current-user root store, remove that trust in the desktop app before retiring the instance.

## Reporting a vulnerability

Send a private report to [hello@jamesgould.dev](mailto:hello@jamesgould.dev) with the revision, impact and reproduction steps using synthetic data. Do not post credentials, database files, private keys or unredacted logs in public issues.
