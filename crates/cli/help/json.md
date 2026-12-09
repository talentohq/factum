# factum help json — the JSON envelope

Add `--json` to any command. factum then prints exactly one JSON document on stdout.

Success:

    {"ok": true, "status": "done", "data": {...}, "warnings": [...]}

Error (also one readable line on stderr):

    {"ok": false, "error": {"code": "invoice_not_found", "message": "...",
     "field": "invoice", "hint": "...", "candidates": [{"id": "2026-045", "name": "Casa Verde SL"}]}}

- `code` is stable: branch on it, not on `message`.
- `hint` is the next thing to try, often a command.
- `candidates` appear when what you asked for does not exist but something close does.
  Ask the person which one; do not guess.
- `warnings` never stop anything, but read them: each has `code`, `message` and maybe `hint`.
- The exit code tells the kind of error: `factum help exit-codes`.
- Lists are paged: `data` has `items`, `total`, `returned` and `next` (the flag for the next
  page, or null). Do not draw conclusions from a page that is not the last.
