#!/usr/bin/env python3
"""Re-run a workflow run that failed only because no hosted runner took a job.

GitHub cancels a job when no runner acquires it (seen mostly on macOS arm64).
Such a job has no runner, no steps, and a specific check annotation. A run is
re-run only when every job that did not pass matches all three, so a test
failure, a lost runner, or a manual or superseded cancellation stays red.

Without --apply the decision is printed and nothing is changed.
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import time

MARKER = "was not acquired by Runner"
MAX_ATTEMPTS = 5
PASSED = {"success", "skipped", "neutral"}


def gh(*args: str):
    out = subprocess.run(["gh", "api", *args], check=True, capture_output=True, text=True, encoding="utf-8").stdout
    return json.loads(out) if out.strip() else None


def never_acquired(job: dict, annotations: list[str]) -> bool:
    return (
        job["conclusion"] == "cancelled"
        and not job.get("steps")
        and not job.get("runner_name")
        and any(MARKER in message for message in annotations)
    )


def decide(run: dict, jobs: list[dict], annotations_of, newer_runs: list[dict]) -> tuple[bool, str]:
    if run["conclusion"] not in {"failure", "cancelled"}:
        return False, f"run concluded {run['conclusion']}"
    if run["run_attempt"] >= MAX_ATTEMPTS:
        return False, f"attempt {run['run_attempt']} reached the limit of {MAX_ATTEMPTS}"
    if any(job["status"] != "completed" for job in jobs):
        return False, "some jobs have not completed"
    unfinished = [job for job in jobs if job["conclusion"] not in PASSED]
    if not unfinished:
        return False, "no job failed or was cancelled"
    for job in unfinished:
        if not never_acquired(job, annotations_of(job["id"])):
            return False, f"'{job['name']}' ({job['conclusion']}) is not an unacquired-runner cancellation"
    head = run["head_repository"]["full_name"]
    for other in newer_runs:
        if other["run_number"] > run["run_number"] and other["head_repository"]["full_name"] == head:
            return False, f"superseded by run {other['id']}"
    return True, "never acquired a runner: " + ", ".join(job["name"] for job in unfinished)


def evaluate(repo: str, run_id: int) -> tuple[dict, bool, str]:
    run = gh(f"repos/{repo}/actions/runs/{run_id}")
    jobs_path = f"repos/{repo}/actions/runs/{run_id}/attempts/{run['run_attempt']}/jobs?per_page=100"
    # A dropped job can still read as queued just after the run completes.
    for _ in range(10):
        jobs = [job for page in gh("--paginate", "--slurp", jobs_path) for job in page["jobs"]]
        if all(job["status"] == "completed" for job in jobs):
            break
        time.sleep(30)
    newer = gh(
        "-X", "GET", f"repos/{repo}/actions/workflows/{run['workflow_id']}/runs",
        "-f", f"branch={run['head_branch']}", "-f", f"event={run['event']}", "-f", "per_page=50",
    )["workflow_runs"]

    def annotations_of(job_id: int) -> list[str]:
        return [item["message"] for item in gh(f"repos/{repo}/check-runs/{job_id}/annotations")]

    return (run, *decide(run, jobs, annotations_of, newer))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--run-id", type=int, required=True)
    parser.add_argument("--apply", action="store_true", help="re-run the failed jobs when eligible")
    parser.add_argument("--delay-seconds", type=int, default=300, help="wait per attempt before re-running")
    args = parser.parse_args()
    repo = os.environ["GITHUB_REPOSITORY"]

    run, rerun, reason = evaluate(repo, args.run_id)
    print(f"{'re-run' if rerun else 'leave as is'}: run {args.run_id}: {reason}")
    if not (rerun and args.apply):
        return 0

    time.sleep(args.delay_seconds * run["run_attempt"])
    # A push or a manual re-run may have happened during the wait.
    latest, rerun, reason = evaluate(repo, args.run_id)
    if not rerun or latest["run_attempt"] != run["run_attempt"]:
        print(f"leave as is: state changed while waiting: {reason}")
        return 0
    gh("-X", "POST", f"repos/{repo}/actions/runs/{args.run_id}/rerun-failed-jobs")
    print(f"re-run requested for run {args.run_id}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
