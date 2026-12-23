# Rules for the manifests

Every rule has a number. A service that breaks a rule is reported once for this rule, however many times it breaks it.

## Running

**R01** A service of tier `critical` has at least three replicas. In the region `lab`, one is enough.

**R02** The memory limit is never lower than the memory request, and never more than four times the request.

**R03** The tag of the image is a version. `latest`, `main` and an empty tag are not versions. Services of tier `sandbox` may use anything.

**R04** A service of tier `sandbox` lives ninety days at most after its `created` date. A `keep_until` date that is not in the past makes it
last until then.

## Data

**R05** Personal data stays in the regions whose name starts with `eu-`. A service may store it elsewhere only when its manifest names
an `agreement` that is listed in `agreements.json` and has not expired.

**R06** A service that is `stateful` has backups. They are kept at least 14 days, and at least 35 days when its data is `financial`. A service
that is not stateful needs none.

## Access

**R07** A public service refuses the versions of TLS before 1.2. The services listed in `old_clients.txt` may accept 1.1, never 1.0. This rule says
nothing about the services that are not public.

**R08** Two services never share a host name. All those that share one are reported. The case of the letters does not matter.

**R09** No secret is written in a manifest: the value of a variable whose name ends with `_KEY`, `_TOKEN` or `_PASSWORD` starts with `vault:`.
An empty value is accepted, and so is a variable whose name starts with `PUBLIC_`.

## People

**R10** The name of a service starts with the code of its team, followed by a hyphen. The codes are in `teams.json`. A team that is
not in this file breaks the rule too.

**R11** Services of tier `critical` or `standard` name who is `on_call`: a member of their team, as listed in `teams.json`, or the word `rota` when
the team has at least four members.

**R12** A job with a `schedule` does not run more than once per hour: the minutes of its schedule are a single number. The team `data`
is exempt, except in the region `lab`.
