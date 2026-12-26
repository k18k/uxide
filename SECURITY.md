# Security

Please do not open a public issue for a security problem. Report it privately with [Report a vulnerability](https://github.com/k18k/uxide/security/advisories/new) on GitHub.

Say which version and platform it affects and how to reproduce it.

Uxide is at version 0.2. Fixes go into the latest version only.

Two limits to know about: `storage` is not encrypted, so do not keep secrets in it, and `uxide run web` is a development server, not one for production.
