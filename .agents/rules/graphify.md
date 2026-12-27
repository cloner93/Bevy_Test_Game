---
trigger: always_on
description: Keep the graphify knowledge graph at graphify-out/ up to date after every change and consult it for codebase questions.
---

## graphify

This project maintains a persistent knowledge graph in `graphify-out/`.

### After Every Change
- After modifying any code files (e.g., `src/**/*.rs`, `Cargo.toml`), always run `graphify update .` before finishing the turn so `graphify-out/graph.json`, `graphify-out/graph.html`, and `graphify-out/GRAPH_REPORT.md` stay current (AST-only, no LLM API cost).
- If a refactor deletes symbols/files and `graphify update .` refuses due to the shrink guard, re-run with `graphify update . --force`.
- After modifying documentation files (`README.md`, `docs/*.md`), run `/graphify . --update` (or incremental semantic extraction) so documentation nodes and edges stay synchronized.

### Codebase Queries
- When `graphify-out/graph.json` exists, prefer `graphify query "<question>"`, `graphify path "<A>" "<B>"`, or `graphify explain "<concept>"` first for architecture and relationship questions before broad file grepping.
- Read `graphify-out/GRAPH_REPORT.md` for broad architectural overviews.
