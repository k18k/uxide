"""Runs the steps of one job of a GitHub workflow in the current folder.

    python3 scripts/run-workflow.py .github/workflows/app.yml test
    python3 scripts/run-workflow.py .github/workflows/app.yml android "uxide submit"

Only steps with `run` are run, up to the first one that contains the last
argument. weekly.yml tries the workflow with it that `uxide ci github` writes
for apps: secrets come from the environment, by their names.
"""

import os
import re
import subprocess
import sys

import yaml

path, job, *until = sys.argv[1:]
with open(path) as file:
    workflow = yaml.safe_load(file)


def fill(value):
    """Only what the steps of our own workflow use."""
    value = re.sub(r"\$\{\{ secrets\.(\w+) \}\}", lambda found: os.environ[found[1]], str(value))
    value = value.replace("${{ runner.temp }}", os.environ["RUNNER_TEMP"])
    value = re.sub(r"\$\{\{ inputs\.\w+ \}\}", "", value)
    if "${{" in value:
        sys.exit(f"do not know how to fill in {value}")
    return value


shared = {name: fill(value) for name, value in workflow.get("env", {}).items()}
ran = 0
for step in workflow["jobs"][job]["steps"]:
    command = step.get("run")
    # The command from this repository is there already, and is what is tried.
    if command is None or command.startswith("cargo install uxide-cli"):
        continue
    if until and until[0] in command:
        break
    print(f"\n$ {command}", flush=True)
    own = {name: fill(value) for name, value in step.get("env", {}).items()}
    # As GitHub does: what a step writes to GITHUB_ENV is there for the next one.
    notes = os.path.join(os.environ["RUNNER_TEMP"], f"step-{job}-{ran}.env")
    open(notes, "w").close()
    subprocess.run(
        ["bash", "-e", "-c", command], check=True, env={**os.environ, **shared, **own, "GITHUB_ENV": notes}
    )
    with open(notes) as file:
        shared.update(line.rstrip("\n").split("=", 1) for line in file if "=" in line)
    ran += 1
print(f"\n{ran} steps of the job `{job}` passed.")
