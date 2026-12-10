# The sandbox's environment is not on a command line

`wzdr-sandbox` rendered each variable of a specification as an argument: `--setenv <name> <value>` for
bubblewrap, `env -i <name>=<value>` for `sandbox-exec`. On the host, a command line is public and an
environment is not — measured on Linux: `/proc/<pid>/cmdline` has mode 444, `/proc/<pid>/environ` 400. So for
as long as a run lasted, any user of the machine, and any tool that records command lines, read the run's
token (`WZDR_TOKEN`), and the harness's long-lived one when it is given by a variable
(`CLAUDE_CODE_OAUTH_TOKEN`, mode `token_file`).

1. **The whole environment leaves the command line**, not the variables that look like secrets. A list of
   names would miss the next one, and `[sandbox.env]` is the user's to fill.
2. **Bubblewrap reads its `--setenv` from a descriptor: `--args <fd>`**, the option bubblewrap has for
   arguments that must not be on its command line. They are written to a file that exists in memory only
   (`memfd_create`), so nothing of a token is written to a disk. The descriptor is made close-on-exec and
   that flag is cleared in the child alone, between `fork` and `exec`: no other program the server starts at
   the same moment inherits it. Its number is the one it has in the server — moving it to a fixed number
   could land on a descriptor the standard library uses to report a failed `exec`. Measured with 0.11.0:
   the value shows in the sandbox's environment, on no command line of the tree seen from the host, and
   bubblewrap closes the descriptor before it starts the program.
3. **`Wrapped::command` builds the command; `wrap` stays a function of its arguments.** Handing a
   descriptor to a child takes `unsafe` code, and it belongs in one place rather than in each launcher. So
   `Wrapped` gains `hidden` (the arguments read from the descriptor), `env` (the environment of the sandbox
   program's own process) and the method that turns the whole into a `std::process::Command`. `wrap` cannot
   know the descriptor's number: `Wrapped::args` holds `<fd>` (`HIDDEN_FD`) in its place.
4. **A launcher that spawns `program` and `args` by hand starts nothing.** `--clearenv` stays on the command
   line, before `--args`: bubblewrap stops on « Invalid fd: <fd> ». The other orders were worse — with
   `--clearenv` among the hidden arguments, a launcher that ignores them starts a sandbox that inherits its
   own environment, the server's.
5. **Not done: letting bubblewrap inherit the variables from its own process**, which needs no descriptor
   and no `unsafe`. A bubblewrap installed setuid (distributions without unprivileged user namespaces) has
   the loader remove `LD_LIBRARY_PATH`, `LD_PRELOAD`, `TMPDIR` and others from its environment before it
   runs; and a variable meant for the program inside would first apply to bubblewrap itself, on the host.
   `--clearenv` would also stop being what guarantees that nothing of the server is inherited.
6. **Seatbelt: the variables are the environment `sandbox-exec` is started with.** `sandbox-exec` passes its
   environment on, and has no option to read one from a descriptor: `Wrapped::env` carries the
   specification's variables and `TMPDIR`, `Wrapped::command` clears the launcher's and sets those, and
   `/usr/bin/env -i` leaves the command. Not verified, like the rest of that backend — and one known
   unknown: `sandbox-exec` and `/bin/sh` are protected programs of the system, for which macOS drops the
   `DYLD_*` variables; a `[sandbox.env]` that sets one may not see it arrive.
7. **`libc` enters `wzdr-sandbox`** (already a dependency of the workspace) for `memfd_create`, and for
   `fcntl` and `lseek` in the child. A command may be spawned more than once: each child rewinds the file.

What it does not change: the arguments of the wrapped *program* show on its command line and on
bubblewrap's, like the paths of every mount — a secret is never one of them. And a process of the same
user reads the environment of a run's processes: the sandbox hides the host from the agent, not the agent
from its user.

Tests: `no_value_of_the_environment_shows_on_a_command_line` reads `/proc/<pid>/cmdline` of a live sandbox's
whole tree from the host (red on the former arguments); `the_environment_is_read_from_a_descriptor_not_from_the_command_line`
holds the argument list; test 6 prints the environment from inside, twice from the same command.
