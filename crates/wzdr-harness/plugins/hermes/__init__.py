"""wzdr-steer: hands the messages of the board to a Hermes session.

The board appends one JSON line a message, `{"text": ...}`, to the file named by `WZDR_INBOX`. After
each tool call this hook takes them all, by renaming the file and making an empty one at once, and
appends them to the tool's result. Standard library only: Hermes loads nothing else of ours.

A hook that fails must cost the session nothing: every failure here leaves the result as it is.
"""

import fcntl
import importlib
import itertools
import json
import os

INBOX_VAR = "WZDR_INBOX"
HEADER = "[From the board, while you work]"

_drains = itertools.count()


def _inbox():
    """The inbox's name, in the variables of the session this call belongs to.

    The session's own map when one is bound; the gateway's environment only when none is. Never the
    second as a fallback of the first: a gateway that outlived its run holds the previous run's inbox.
    """
    try:
        module = importlib.import_module("agent.session_client_env")
        bound = module.bound_client_env()
    except Exception:
        # Hermes's own function is gone or changed: deliver nothing rather than drain a file at random.
        return None
    if bound is None:
        return os.environ.get(INBOX_VAR) or None
    try:
        return bound.get(INBOX_VAR) or None
    except Exception:
        return None


def _drain(inbox):
    """Every message, oldest first. The file is renamed, made empty again, read under its lock, removed."""
    taken = os.path.join(
        os.path.dirname(inbox) or ".", "taken-py-%d-%d" % (os.getpid(), next(_drains))
    )
    try:
        os.rename(inbox, taken)
    except OSError:
        return []
    try:
        # Made before the read: a writer that comes in between finds the file, or makes it itself.
        os.close(os.open(inbox, os.O_WRONLY | os.O_CREAT | os.O_APPEND, 0o600))
    except OSError:
        pass
    try:
        with open(taken, "rb") as handle:
            # A writer that had the file open holds its lock: wait for its line.
            fcntl.flock(handle, fcntl.LOCK_EX)
            content = handle.read()
    except OSError:
        content = b""
    finally:
        try:
            os.remove(taken)
        except OSError:
            pass
    messages = []
    for line in content.decode("utf-8", "replace").splitlines():
        if not line.strip():
            continue
        try:
            value = json.loads(line)
            text = value.get("text") if isinstance(value, dict) else None
            messages.append(text if isinstance(text, str) else line)
        except ValueError:
            messages.append(line)
    return messages


def transform_tool_result(tool_name=None, args=None, result=None, **_):
    """The result with the board's messages after it; None leaves it as it is."""
    if not isinstance(result, str):
        return None
    try:
        inbox = _inbox()
        if not inbox:
            return None
        messages = _drain(inbox)
        if not messages:
            return None
        return result + "\n\n" + HEADER + "\n" + "\n\n".join(messages)
    except Exception:
        return None


def register(ctx):
    ctx.register_hook("transform_tool_result", transform_tool_result)
