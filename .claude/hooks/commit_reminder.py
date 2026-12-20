"""PostToolUse hook: after a `git commit`, reminds to keep the tickets of both projects up to date. Never blocks."""
import json
import re
import sys

data = json.load(sys.stdin)
if not re.search(r"\bgit\b[^\n|;&]*\bcommit\b", str((data.get("tool_input") or {}).get("command", ""))):
    sys.exit(0)

text = ("Tickets: close those this commit finishes, and open an issue for each thing noticed and left for later. "
        "If the mod can adopt this or retire a tool, open an `editor` issue in Laconiq/lego-potc-rebricked. "
        "Nothing to add: carry on.")
print(json.dumps({"hookSpecificOutput": {"hookEventName": "PostToolUse", "additionalContext": text}}))
