# factum help exit-codes

| Code | Meaning                                    | What an agent should do                       |
|------|--------------------------------------------|-----------------------------------------------|
| 0    | Done (also a preview)                      | Read `status` and `data`                      |
| 1    | Unexpected error                           | Report it; do not retry in a loop             |
| 2    | Bad usage or input                         | Fix it using `field` and `hint`               |
| 3    | Not found or ambiguous                     | Pick from `candidates` or ask the person      |
| 4    | The current state does not allow it        | Re-read and preview again; never force        |
| 5    | The person must confirm first              | Show the preview, wait for a yes, confirm     |

The same table, as JSON: `factum surface --json` → `exit_codes`.
