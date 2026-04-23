# Migration Strategy

- Migration files live in the repository-level `migrations/` directory.
- Released migration numbers are append-only and must never be rewritten.
- Each migration is a standalone SQL file named with a zero-padded numeric prefix, for example `0001_initial.sql`.
- `PRAGMA user_version` is the authoritative schema version marker.
- M1 freezes only the initial table set and migration policy; repository execution is implemented later.
