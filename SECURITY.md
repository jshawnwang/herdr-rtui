# Security policy

## Reporting a vulnerability

Please do **not** open a public issue for a security problem.

Report it privately through GitHub's private vulnerability
reporting for this repository: the **Security** tab →
**Report a vulnerability** (GitHub Security Advisories). That
route is visible only to the reporter and the maintainers.

If that button is not available to you, open a minimal public
issue titled `security: private contact request` with **no
technical details**, and a maintainer will arrange a private
channel. Never post exploit details, credentials, tokens, or
private/machine-specific information in a public issue.

## What to include (in the private report)

- herdr-rtui version or dev stamp (`herdr-rtui --version`), OS,
  and terminal.
- Steps to reproduce, expected vs actual behavior, and impact.
- Whether the issue needs a specific config, mod, or network
  exposure (for example a shared session or the local web face).

## Scope and expectations

herdr-rtui is a terminal client; mods run as trusted local code
unless a surface documents a sandbox/trust gate. Reports about
a documented trust boundary being bypassed are in scope; "a mod
I chose to install can run code" is the documented model, not a
vulnerability. Fixes ship through the normal issue → PR → CI →
dev-build flow, with the advisory published after the fix is
available. There is no bug-bounty program.
