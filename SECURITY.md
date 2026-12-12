# Security policy

## Reporting a vulnerability

Do not open a public issue for a vulnerability.

Report it privately through GitHub: on the repository page open the
**Security** tab and choose **Report a vulnerability**
(<https://github.com/albertdh108/obvia/security/advisories/new>). This creates
a private security advisory that only you and the maintainers can see.

Please include:

- the affected part (module, route, screen) and the commit or version;
- how to reproduce it, or a proof of concept;
- what an attacker can reach: data of the same company, data of another
  company (tenant), the server itself;
- whether the code concerned also exists in upstream
  [kovacsdavid/obvia](https://github.com/kovacsdavid/obvia), if you know.

Never use real company or personal data in a report; a test company is
enough.

## What happens next

| Step | Aim |
|---|---|
| Acknowledgement | within 7 days |
| First assessment (confirmed or not, severity) | within 14 days |
| Fix and advisory | depends on severity; the reporter is kept informed in the advisory |

The advisory is published once a fix is available on `main`. Reporters are
credited unless they prefer not to be. When the vulnerability is in code that
comes from upstream, the maintainers take care of informing upstream before
publication.

## Supported versions

Only the `main` branch receives security fixes. There are no maintained
release branches yet.

## For maintainers

Private vulnerability reporting must be switched on in the repository
settings (Settings, Code security, Private vulnerability reporting) for the
link above to work.
