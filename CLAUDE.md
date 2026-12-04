@AGENTS.md

## Khusus Claude Code

Skill proyek (`.claude/skills/`), dipanggil otomatis atau lewat `/nama`:

- `/rustrest-feature` — membuat modul domain/CRUD baru end-to-end (migration → repo → service → handler → routes → test).
- `/rustrest-migration` — migration baru, seed permission RBAC, dan pembaruan cache `.sqlx/`.
- `/rustrest-endpoint` — menambah satu endpoint ke modul yang sudah ada (guard, DTO, upload, paginasi).

Subagent `rustrest-reviewer` (`.claude/agents/`) memeriksa diff terhadap aturan di AGENTS.md;
jalankan sebelum commit untuk perubahan yang menyentuh handler, SQL, auth, atau migration.
